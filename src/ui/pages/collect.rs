use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{
    Adjustment,
    Align::Start,
    Box as GtkBox, Button, CheckButton, ComboBoxText, Frame, Grid, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, SpinButton, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use super::{ConfigRef, labeled_row, section, spin_with_default};
use crate::core::blender_shrine::{BlenderItem, BlenderShrineState, RepeatLimit};
use crate::core::collect::{
    AntPassAction, MEMORY_MATCH_ITEMS, MemoryMatchGame, MondoAction, MondoLootDirection,
    commando_chick_health,
};
use crate::core::config::GatherConfig;
use crate::log_error;

type BoolGetter = Rc<dyn Fn(&GatherConfig) -> bool>;
type BoolSetter = Rc<dyn Fn(&mut GatherConfig, bool)>;
type FloatSetter = Rc<dyn Fn(&mut GatherConfig, f64)>;
type ByteGetter = Rc<dyn Fn(&GatherConfig) -> u8>;
type ByteSetter = Rc<dyn Fn(&mut GatherConfig, u8)>;
type RefreshFn = Rc<dyn Fn()>;
type CheckSpec = (CheckButton, BoolGetter, BoolSetter);
type StingerFieldSpec = (&'static str, u32, BoolGetter, BoolSetter);

fn save_config(config: &ConfigRef, account: u32) {
    if let Err(error) = config.borrow().save_settings(account) {
        log_error!(account, "failed to save collect settings: {error:#}");
    }
}

fn show_message(parent: Option<&Window>, title: &str, body: &str) {
    let window = Window::builder()
        .title(title)
        .modal(true)
        .default_width(420)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let label = Label::new(Some(body));
    label.set_wrap(true);
    label.set_halign(Start);
    content.append(&label);
    let ok = Button::with_label("OK");
    {
        let window = window.clone();
        ok.connect_clicked(move |_| window.close());
    }
    content.append(&ok);
    window.set_child(Some(&content));
    window.present();
}

fn confirm_dialog(
    parent: Option<&Window>,
    title: &str,
    body: &str,
    yes_label: &str,
    no_label: &str,
    on_yes: RefreshFn,
    on_no: RefreshFn,
) {
    let window = Window::builder()
        .title(title)
        .modal(true)
        .default_width(420)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let label = Label::new(Some(body));
    label.set_wrap(true);
    label.set_halign(Start);
    content.append(&label);
    let buttons = GtkBox::new(Horizontal, 8);
    let yes = Button::with_label(yes_label);
    let no = Button::with_label(no_label);
    {
        let window = window.clone();
        yes.connect_clicked(move |_| {
            window.close();
            on_yes();
        });
    }
    {
        let window = window.clone();
        no.connect_clicked(move |_| {
            window.close();
            on_no();
        });
    }
    buttons.append(&yes);
    buttons.append(&no);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.present();
}

fn make_spin(value: f64, min: f64, max: f64, step: f64, digits: u32) -> SpinButton {
    let adjustment = Adjustment::new(value, min, max, step, step.max(1.0), 0.0);
    let spin = SpinButton::new(Some(&adjustment), step, digits);
    spin.set_value(value);
    spin.set_width_request(90);
    spin
}

fn on_off_check(label: &str) -> CheckButton {
    let check = CheckButton::with_label(label);
    check.set_halign(Start);
    check
}

fn wire_check(
    check: &CheckButton,
    config: &ConfigRef,
    account: u32,
    syncing: &Rc<Cell<bool>>,
    refresh: &RefreshFn,
    setter: BoolSetter,
) {
    let config = Rc::clone(config);
    let syncing = Rc::clone(syncing);
    let refresh = Rc::clone(refresh);
    check.connect_toggled(move |cb| {
        if syncing.get() {
            return;
        }
        let enabled = cb.is_active();
        {
            let mut current = config.borrow_mut();
            current.merge_disk_boost_runtime(account);
            setter(&mut current, enabled);
        }
        save_config(&config, account);
        refresh();
    });
}

fn wire_spin(
    spin: &SpinButton,
    config: &ConfigRef,
    account: u32,
    syncing: &Rc<Cell<bool>>,
    refresh: &RefreshFn,
    setter: FloatSetter,
) {
    let config = Rc::clone(config);
    let syncing = Rc::clone(syncing);
    let refresh = Rc::clone(refresh);
    spin.connect_value_changed(move |spin| {
        if syncing.get() {
            return;
        }
        let value = spin.value();
        {
            let mut current = config.borrow_mut();
            current.merge_disk_boost_runtime(account);
            setter(&mut current, value);
        }
        save_config(&config, account);
        refresh();
    });
}

const BUG_LABELS: [(&str, u32); 6] = [
    ("Ladybugs", 0),
    ("Rhino Beetles", 1),
    ("Spider", 2),
    ("Mantis", 3),
    ("Scorpions", 4),
    ("Werewolf", 5),
];

pub fn build_page(account: u32, config: ConfigRef) -> GtkBox {
    let outer = GtkBox::builder()
        .orientation(Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    let sub_stack = gtk::Stack::builder().visible(true).vexpand(true).build();
    let switcher = gtk::StackSwitcher::builder().stack(&sub_stack).build();
    switcher.set_halign(Start);
    outer.append(&switcher);

    let syncing = Rc::new(Cell::new(false));
    let refresh_holder: Rc<RefCell<Option<RefreshFn>>> = Rc::new(RefCell::new(None));
    let refresh: RefreshFn = {
        let holder = Rc::clone(&refresh_holder);
        Rc::new(move || {
            if let Some(refresh) = holder.borrow().as_ref() {
                refresh();
            }
        })
    };
    let mut basic_checks: Vec<CheckSpec> = Vec::new();
    let mut add_basic = |check: CheckButton, getter: BoolGetter, setter: BoolSetter| {
        basic_checks.push((check.clone(), getter, setter));
        check
    };

    // -------------------- COLLECT SUBTAB --------------------
    let collect_page_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .min_content_width(900)
        .build();
    let collect_page = GtkBox::builder()
        .orientation(Horizontal)
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(8)
        .margin_end(8)
        .build();
    collect_page_scroll.set_child(Some(&collect_page));
    let col_left = GtkBox::new(Vertical, 8);
    let col_mid = GtkBox::new(Vertical, 8);
    let col_right = GtkBox::new(Vertical, 8);
    collect_page.append(&col_left);
    collect_page.append(&col_mid);
    collect_page.append(&col_right);

    // Collect frame
    let (collect_frame, collect_box) = section("Collect");
    let clock_check = add_basic(
        on_off_check("Clock (tickets)"),
        Rc::new(|cfg| cfg.collect.clock_check),
        Rc::new(|cfg, value| cfg.collect.clock_check = value),
    );
    collect_box.append(&clock_check);

    let mondo_row = GtkBox::new(Horizontal, 4);
    let mondo_check = add_basic(
        on_off_check("Mondo"),
        Rc::new(|cfg| cfg.collect.mondo_buff_check),
        Rc::new(|cfg, value| cfg.collect.mondo_buff_check = value),
    );
    let mondo_left = Button::with_label("<");
    let mondo_label = Label::new(None);
    mondo_label.set_width_chars(7);
    let mondo_right = Button::with_label(">");
    mondo_row.append(&mondo_check);
    mondo_row.append(&mondo_left);
    mondo_row.append(&mondo_label);
    mondo_row.append(&mondo_right);
    collect_box.append(&mondo_row);

    let mondo_points = GtkBox::new(Horizontal, 4);
    mondo_points.append(&Label::new(Some("\u{21b3}")));
    let mondo_secs = make_spin(120.0, 1.0, 999.0, 1.0, 0);
    let mondo_secs_label = Label::new(Some("Secs"));
    let mondo_loot_label = Label::new(Some("Loot:"));
    let mld_left = Button::with_label("<");
    let mld_label = Label::new(None);
    mld_label.set_width_chars(7);
    let mld_right = Button::with_label(">");
    mondo_points.append(&mondo_secs);
    mondo_points.append(&mondo_secs_label);
    mondo_points.append(&mondo_loot_label);
    mondo_points.append(&mld_left);
    mondo_points.append(&mld_label);
    mondo_points.append(&mld_right);
    collect_box.append(&mondo_points);

    let ant_row = GtkBox::new(Horizontal, 4);
    let ant_check = add_basic(
        on_off_check("Ant"),
        Rc::new(|cfg| cfg.collect.ant_pass_check),
        Rc::new(|cfg, value| cfg.collect.ant_pass_check = value),
    );
    let apa_left = Button::with_label("<");
    let apa_label = Label::new(None);
    apa_label.set_width_chars(9);
    let apa_right = Button::with_label(">");
    ant_row.append(&ant_check);
    ant_row.append(&apa_left);
    ant_row.append(&apa_label);
    ant_row.append(&apa_right);
    collect_box.append(&ant_row);
    let ant_buy_row = GtkBox::new(Horizontal, 4);
    ant_buy_row.append(&Label::new(Some("\u{21b3}")));
    let ant_buy_check = on_off_check("Use Tickets");
    ant_buy_row.append(&ant_buy_check);
    collect_box.append(&ant_buy_row);
    let honeystorm_check = add_basic(
        on_off_check("Honeystorm"),
        Rc::new(|cfg| cfg.collect.honeystorm_check),
        Rc::new(|cfg, value| cfg.collect.honeystorm_check = value),
    );
    collect_box.append(&honeystorm_check);
    col_left.append(&collect_frame);

    // Memory Match frame
    let (memory_frame, memory_box) = section("Memory Match");
    let mut memory_checks = Vec::new();
    for (label, check) in [
        (
            "Normal",
            add_basic(
                on_off_check("Normal"),
                Rc::new(|cfg| cfg.collect.normal_memory_match_check),
                Rc::new(|cfg, value| cfg.collect.normal_memory_match_check = value),
            ),
        ),
        ("Night", on_off_check("Night")),
        (
            "Mega",
            add_basic(
                on_off_check("Mega"),
                Rc::new(|cfg| cfg.collect.mega_memory_match_check),
                Rc::new(|cfg, value| cfg.collect.mega_memory_match_check = value),
            ),
        ),
        (
            "Extreme",
            add_basic(
                on_off_check("Extreme"),
                Rc::new(|cfg| cfg.collect.extreme_memory_match_check),
                Rc::new(|cfg, value| cfg.collect.extreme_memory_match_check = value),
            ),
        ),
    ] {
        let _ = label;
        memory_checks.push(check.clone());
    }
    let memory_grid = Grid::builder().column_spacing(16).row_spacing(4).build();
    for (index, check) in memory_checks.iter().enumerate() {
        memory_grid.attach(check, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    memory_box.append(&memory_grid);
    let night_check = memory_checks[1].clone();
    // Night Memory Match warning dialog.
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let refresh = Rc::clone(&refresh);
        let outer_root = outer.clone();
        night_check.connect_toggled(move |cb| {
            if syncing.get() {
                return;
            }
            let enabled = cb.is_active();
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current.collect.night_memory_match_check = enabled;
            }
            save_config(&config, account);
            refresh();
            if enabled {
                let parent = outer_root.root().and_downcast::<Window>();
                show_message(
                    parent.as_ref(),
                    "Night Memory Match",
                    "The night memory match path is heavily affected by lag and haste! This is because there are no good anchor points to align to. It works best at standard movespeeds and without haste. If it doesn't work for you, we recommend disabling it.",
                );
            }
        });
    }
    let memory_options = Button::with_label("Options");
    {
        let config = Rc::clone(&config);
        let outer_root = outer.clone();
        let refresh = Rc::clone(&refresh);
        memory_options.connect_clicked(move |_| {
            let parent = outer_root.root().and_downcast::<Window>();
            open_memory_match_options_dialog(
                parent.as_ref(),
                account,
                Rc::clone(&config),
                Rc::clone(&refresh),
            );
        });
    }
    memory_box.append(&memory_options);
    col_left.append(&memory_frame);

    // Dispensers
    let (dispensers_frame, dispensers_box) = section("Dispensers");
    let dispensers_grid = Grid::builder().column_spacing(16).row_spacing(4).build();
    let dispenser_checks: Vec<CheckButton> = vec![
        add_basic(
            on_off_check("Honey"),
            Rc::new(|cfg| cfg.collect.honey_dis_check),
            Rc::new(|cfg, value| cfg.collect.honey_dis_check = value),
        ),
        add_basic(
            on_off_check("Treat"),
            Rc::new(|cfg| cfg.collect.treat_dis_check),
            Rc::new(|cfg, value| cfg.collect.treat_dis_check = value),
        ),
        add_basic(
            on_off_check("Blueberry"),
            Rc::new(|cfg| cfg.collect.blueberry_dis_check),
            Rc::new(|cfg, value| cfg.collect.blueberry_dis_check = value),
        ),
        add_basic(
            on_off_check("Strawberry"),
            Rc::new(|cfg| cfg.collect.strawberry_dis_check),
            Rc::new(|cfg, value| cfg.collect.strawberry_dis_check = value),
        ),
        add_basic(
            on_off_check("Coconut"),
            Rc::new(|cfg| cfg.boost.coconut_dis_check),
            Rc::new(|cfg, value| cfg.boost.coconut_dis_check = value),
        ),
        add_basic(
            on_off_check("Royal Jelly"),
            Rc::new(|cfg| cfg.collect.royal_jelly_dis_check),
            Rc::new(|cfg, value| cfg.collect.royal_jelly_dis_check = value),
        ),
        add_basic(
            on_off_check("Glue"),
            Rc::new(|cfg| cfg.collect.glue_dis_check),
            Rc::new(|cfg, value| cfg.collect.glue_dis_check = value),
        ),
        add_basic(
            on_off_check("Robo Pass"),
            Rc::new(|cfg| cfg.collect.robo_pass_check),
            Rc::new(|cfg, value| cfg.collect.robo_pass_check = value),
        ),
    ];
    for (index, check) in dispenser_checks.iter().enumerate() {
        dispensers_grid.attach(check, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    dispensers_box.append(&dispensers_grid);
    col_mid.append(&dispensers_frame);

    // Beesmas
    let (beesmas_frame, beesmas_box) = section("Beesmas (Inactive)");
    let beesmas_toggle = Button::with_label("Enable Beesmas (Manual)");
    let beesmas_enable_box = GtkBox::new(Horizontal, 8);
    beesmas_enable_box.append(&beesmas_toggle);
    let beesmas_hint = Label::new(Some("Auto-fetch is not ported; use this manual switch."));
    beesmas_enable_box.append(&beesmas_hint);
    beesmas_box.append(&beesmas_enable_box);
    let mut beesmas_checks = Vec::new();
    for (label, getter, setter) in [
        (
            "Allow Gather Interrupt",
            Rc::new(|cfg: &GatherConfig| cfg.collect.beesmas_gather_interrupt_check) as BoolGetter,
            Rc::new(|cfg: &mut GatherConfig, value| {
                cfg.collect.beesmas_gather_interrupt_check = value
            }) as BoolSetter,
        ),
        (
            "Stockings",
            Rc::new(|cfg: &GatherConfig| cfg.collect.stockings_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.stockings_check = value),
        ),
        (
            "Honey Wreath",
            Rc::new(|cfg: &GatherConfig| cfg.collect.wreath_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.wreath_check = value),
        ),
        (
            "Feast",
            Rc::new(|cfg: &GatherConfig| cfg.collect.feast_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.feast_check = value),
        ),
        (
            "Robo Party De-level",
            Rc::new(|cfg: &GatherConfig| cfg.collect.rbp_delevel_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.rbp_delevel_check = value),
        ),
        (
            "Gingerbread",
            Rc::new(|cfg: &GatherConfig| cfg.collect.gingerbread_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.gingerbread_check = value),
        ),
        (
            "Snow Machine",
            Rc::new(|cfg: &GatherConfig| cfg.collect.snow_machine_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.snow_machine_check = value),
        ),
        (
            "Candles",
            Rc::new(|cfg: &GatherConfig| cfg.collect.candles_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.candles_check = value),
        ),
        (
            "Winter Memory Match",
            Rc::new(|cfg: &GatherConfig| cfg.collect.winter_memory_match_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.winter_memory_match_check = value),
        ),
        (
            "Samovar",
            Rc::new(|cfg: &GatherConfig| cfg.collect.samovar_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.samovar_check = value),
        ),
        (
            "Lid Art",
            Rc::new(|cfg: &GatherConfig| cfg.collect.lid_art_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.lid_art_check = value),
        ),
        (
            "Gummy Beacon",
            Rc::new(|cfg: &GatherConfig| cfg.collect.gummy_beacon_check),
            Rc::new(|cfg: &mut GatherConfig, value| cfg.collect.gummy_beacon_check = value),
        ),
    ] {
        let check = add_basic(on_off_check(label), getter, setter);
        beesmas_checks.push(check);
    }
    let beesmas_grid = Grid::builder().column_spacing(16).row_spacing(4).build();
    for (index, check) in beesmas_checks.iter().enumerate() {
        beesmas_grid.attach(check, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    beesmas_box.append(&beesmas_grid);
    col_mid.append(&beesmas_frame);
    {
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        beesmas_toggle.connect_clicked(move |_| {
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current.collect.beesmas_active = !current.collect.beesmas_active;
            }
            save_config(&config, account);
            refresh();
        });
    }

    col_right.append(&build_blender_config(account, &outer));

    // -------------------- KILL SUBTAB --------------------
    let kill_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .min_content_width(900)
        .build();
    let kill_page = GtkBox::builder()
        .orientation(Horizontal)
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(8)
        .margin_end(8)
        .build();
    kill_scroll.set_child(Some(&kill_page));
    let kill_left = GtkBox::new(Vertical, 8);
    let kill_mid = GtkBox::new(Vertical, 8);
    kill_page.append(&kill_left);
    kill_page.append(&kill_mid);

    // Bug Run
    let (bugrun_frame, bugrun_box) = section("Bug Run");
    let bug_header = GtkBox::new(Horizontal, 8);
    let select_all = CheckButton::with_label("Select All");
    select_all.set_halign(Start);
    bug_header.append(&select_all);
    let respawn_spin = make_spin(0.0, 0.0, 40.0, 1.0, 0);
    let respawn_label = Label::new(Some("Monster Respawn Time"));
    let respawn_percent = Label::new(Some("–       %"));
    let respawn_help = Button::with_label("?");
    bug_header.append(&respawn_label);
    bug_header.append(&respawn_spin);
    bug_header.append(&respawn_percent);
    bug_header.append(&respawn_help);
    bugrun_box.append(&bug_header);
    let bug_interrupt = add_basic(
        on_off_check("Allow Gather Interrupt"),
        Rc::new(|cfg| cfg.collect.bugrun_interrupt_check),
        Rc::new(|cfg, value| cfg.collect.bugrun_interrupt_check = value),
    );
    bugrun_box.append(&bug_interrupt);
    let bug_grid = Grid::builder().column_spacing(12).row_spacing(4).build();
    bug_grid.attach(&Label::new(Some("Loot")), 0, 0, 1, 1);
    bug_grid.attach(&Label::new(Some("Kill")), 1, 0, 1, 1);
    let mut bug_checks: Vec<(CheckButton, CheckButton)> = Vec::new();
    for (index, (label, _)) in BUG_LABELS.iter().enumerate() {
        let loot_getters: [BoolGetter; 6] = [
            Rc::new(|cfg| cfg.collect.bugrun_ladybugs_loot),
            Rc::new(|cfg| cfg.collect.bugrun_rhino_beetles_loot),
            Rc::new(|cfg| cfg.collect.bugrun_spider_loot),
            Rc::new(|cfg| cfg.collect.bugrun_mantis_loot),
            Rc::new(|cfg| cfg.collect.bugrun_scorpions_loot),
            Rc::new(|cfg| cfg.collect.bugrun_werewolf_loot),
        ];
        let loot_setters: [BoolSetter; 6] = [
            Rc::new(|cfg, value| cfg.collect.bugrun_ladybugs_loot = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_rhino_beetles_loot = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_spider_loot = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_mantis_loot = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_scorpions_loot = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_werewolf_loot = value),
        ];
        let kill_getters: [BoolGetter; 6] = [
            Rc::new(|cfg| cfg.collect.bugrun_ladybugs_check),
            Rc::new(|cfg| cfg.collect.bugrun_rhino_beetles_check),
            Rc::new(|cfg| cfg.collect.bugrun_spider_check),
            Rc::new(|cfg| cfg.collect.bugrun_mantis_check),
            Rc::new(|cfg| cfg.collect.bugrun_scorpions_check),
            Rc::new(|cfg| cfg.collect.bugrun_werewolf_check),
        ];
        let kill_setters: [BoolSetter; 6] = [
            Rc::new(|cfg, value| cfg.collect.bugrun_ladybugs_check = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_rhino_beetles_check = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_spider_check = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_mantis_check = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_scorpions_check = value),
            Rc::new(|cfg, value| cfg.collect.bugrun_werewolf_check = value),
        ];
        let loot = add_basic(
            CheckButton::new(),
            loot_getters[index].clone(),
            loot_setters[index].clone(),
        );
        let kill = add_basic(
            on_off_check(label),
            kill_getters[index].clone(),
            kill_setters[index].clone(),
        );
        bug_grid.attach(&loot, 0, (index + 1) as i32, 1, 1);
        bug_grid.attach(&kill, 1, (index + 1) as i32, 1, 1);
        bug_checks.push((loot, kill));
    }
    bugrun_box.append(&bug_grid);
    kill_left.append(&bugrun_frame);
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let refresh = Rc::clone(&refresh);
        let checks = bug_checks.clone();
        let interrupt = bug_interrupt.clone();
        select_all.connect_toggled(move |cb| {
            if syncing.get() {
                return;
            }
            let value = cb.is_active();
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current.collect.bugrun_interrupt_check = value;
                current.collect.bugrun_ladybugs_check = value;
                current.collect.bugrun_ladybugs_loot = value;
                current.collect.bugrun_rhino_beetles_check = value;
                current.collect.bugrun_rhino_beetles_loot = value;
                current.collect.bugrun_spider_check = value;
                current.collect.bugrun_spider_loot = value;
                current.collect.bugrun_mantis_check = value;
                current.collect.bugrun_mantis_loot = value;
                current.collect.bugrun_scorpions_check = value;
                current.collect.bugrun_scorpions_loot = value;
                current.collect.bugrun_werewolf_check = value;
                current.collect.bugrun_werewolf_loot = value;
            }
            let _ = (&checks, &interrupt);
            save_config(&config, account);
            refresh();
        });
    }
    wire_spin(
        &respawn_spin,
        &config,
        account,
        &syncing,
        &refresh,
        Rc::new(|cfg, value| cfg.collect.monster_respawn_time = (value.round() as u32).min(40)),
    );
    {
        let outer_root = outer.clone();
        respawn_help.connect_clicked(move |_| {
            let parent = outer_root.root().and_downcast::<Window>();
            show_message(
                parent.as_ref(),
                "Monster Respawn Time",
                "DESCRIPTION:\nEnter the sum of all of your Monster Respawn Time buffs here. These can come from:\n- Gifted Vicious Bee (-15%)\n- Stick Bug Amulet (up to -10%)\n- Icicles Beequip (-1% to -5%)\n\nEXAMPLE:\nI have a Gifted Vicious Bee (-15%), a Stick Bug Amulet with -8% Monster Respawn Time, and 2 Icicles Beequips with -2% Monster Respawn Time each.\nI will enter '27' in the input box.",
            );
        });
    }

    // Stingers
    let (stingers_frame, stingers_box) = section("Stingers");
    let stinger_row = GtkBox::new(Horizontal, 8);
    let stinger_check = add_basic(
        on_off_check("Kill Vicious Bee"),
        Rc::new(|cfg| cfg.collect.stinger_check),
        Rc::new(|cfg, value| cfg.collect.stinger_check = value),
    );
    let daily_check = add_basic(
        on_off_check("Only Daily Bonus"),
        Rc::new(|cfg| cfg.collect.stinger_daily_bonus_check),
        Rc::new(|cfg, value| cfg.collect.stinger_daily_bonus_check = value),
    );
    stinger_row.append(&stinger_check);
    stinger_row.append(&daily_check);
    stingers_box.append(&stinger_row);
    let fields_grid = Grid::builder().column_spacing(12).row_spacing(4).build();
    fields_grid.attach(&Label::new(Some("Fields:")), 0, 0, 1, 1);
    let stinger_field_specs: [StingerFieldSpec; 6] = [
        (
            "Clover",
            0,
            Rc::new(|cfg| cfg.collect.stinger_clover_check),
            Rc::new(|cfg, value| cfg.collect.stinger_clover_check = value),
        ),
        (
            "Spider",
            5,
            Rc::new(|cfg| cfg.collect.stinger_spider_check),
            Rc::new(|cfg, value| cfg.collect.stinger_spider_check = value),
        ),
        (
            "Cactus",
            15,
            Rc::new(|cfg| cfg.collect.stinger_cactus_check),
            Rc::new(|cfg, value| cfg.collect.stinger_cactus_check = value),
        ),
        (
            "Rose",
            15,
            Rc::new(|cfg| cfg.collect.stinger_rose_check),
            Rc::new(|cfg, value| cfg.collect.stinger_rose_check = value),
        ),
        (
            "Mountain Top",
            25,
            Rc::new(|cfg| cfg.collect.stinger_mountain_top_check),
            Rc::new(|cfg, value| cfg.collect.stinger_mountain_top_check = value),
        ),
        (
            "Pepper",
            35,
            Rc::new(|cfg| cfg.collect.stinger_pepper_check),
            Rc::new(|cfg, value| cfg.collect.stinger_pepper_check = value),
        ),
    ];
    let mut stinger_field_checks = Vec::new();
    for (index, (label, required, getter, setter)) in stinger_field_specs.iter().enumerate() {
        let check = CheckButton::with_label(label);
        check.set_halign(Start);
        check.set_active(getter(&config.borrow()));
        {
            let config = Rc::clone(&config);
            let syncing = Rc::clone(&syncing);
            let refresh = Rc::clone(&refresh);
            let outer_root = outer.clone();
            let setter = Rc::clone(setter);
            let getter = Rc::clone(getter);
            let required = *required;
            let label = *label;
            let check_clone = check.clone();
            check.connect_toggled(move |cb| {
                if syncing.get() {
                    return;
                }
                let enabled = cb.is_active();
                let current_value = getter(&config.borrow());
                if enabled == current_value {
                    return;
                }
                let apply = {
                    let mut current = config.borrow_mut();
                    current.merge_disk_boost_runtime(account);
                    setter(&mut current, enabled);
                    current.collect.stinger_check
                };
                let _ = apply;
                save_config(&config, account);
                refresh();
                if enabled {
                    let hive_bees = config.borrow().hive_bees;
                    if hive_bees < required {
                        let parent = outer_root.root().and_downcast::<Window>();
                        let cb = check_clone.clone();
                        let config_no = Rc::clone(&config);
                        let setter_no = Rc::clone(&setter);
                        let refresh_no = Rc::clone(&refresh);
                        confirm_dialog(
                            parent.as_ref(),
                            "Low Bee Warning",
                            &format!(
                                "Are you sure you want to enable {label}?\nYou currently have {hive_bees} bees, but this field requires at least {required} bees.\n\nPress 'Yes' to enable anyway, or 'No' to keep it disabled."
                            ),
                            "Yes",
                            "No",
                            Rc::new(|| {}),
                            Rc::new(move || {
                                {
                                    let mut current = config_no.borrow_mut();
                                    setter_no(&mut current, false);
                                }
                                save_config(&config_no, account);
                                cb.set_active(false);
                                refresh_no();
                            }),
                        );
                    }
                }
            });
        }
        fields_grid.attach(&check, (index % 3) as i32 + 1, (index / 3) as i32, 1, 1);
        stinger_field_checks.push(check);
    }
    stingers_box.append(&fields_grid);
    kill_mid.append(&stingers_frame);

    // Bosses
    let (bosses_frame, bosses_box) = section("Bosses");
    let bosses_header = GtkBox::new(Horizontal, 8);
    let bosses_help = Button::with_label("?");
    let options_label = Label::new(Some("Options"));
    let health_label = Label::new(Some("Health"));
    let time_label = Label::new(Some("Time"));
    bosses_header.append(&bosses_help);
    bosses_header.append(&options_label);
    bosses_header.append(&health_label);
    bosses_header.append(&time_label);
    bosses_box.append(&bosses_header);
    {
        let outer_root = outer.clone();
        bosses_help.connect_clicked(move |_| {
            let parent = outer_root.root().and_downcast::<Window>();
            show_message(
                parent.as_ref(),
                "Boss configuration",
                "DESCRIPTION:\nThe Bosses menu allows for you to customize whether to wait for baby love, to keep your old amulet or keep it on the screen for manual input and to configure the health and time interval for Snail and chick.\n\nBaby Love:\nThe baby love option will allow for the macro to wait a certain amount of time to try to get a baby love token to increase loot luck. This option is only for king beetle and tunnel bear.\n\nBoss Amulet options:\nEnabling the checkbox will allow for the macro to automatically keep your old amulet so that you don't lose your perfect amulet.\nUnchecking this box will allow for the amulet prompt to stay on screen for manual input whether to keep or replace.\nThe only bosses with this feature are Stump Snail and King beetle\n\nBoss health/time settings:\nEnter the boss's health in the text box.\nThe health needs to be written in without commas separating the health and it will automatically be converted into a percentage.\nAs for the time, the time options are in 5,10,15 minutes with another option being the kill option.\nThe Kill option will basically attack the boss until the boss dies or if you die.\nThe only bosses with this feature are Stump Snail and Commando Chick.",
            );
        });
    }
    let bosses_grid = Grid::builder().column_spacing(8).row_spacing(4).build();
    let king_check = add_basic(
        on_off_check("King Beetle"),
        Rc::new(|cfg| cfg.collect.king_beetle_check),
        Rc::new(|cfg, value| cfg.collect.king_beetle_check = value),
    );
    let king_baby = add_basic(
        on_off_check("Baby Love"),
        Rc::new(|cfg| cfg.collect.king_beetle_baby_check),
        Rc::new(|cfg, value| cfg.collect.king_beetle_baby_check = value),
    );
    let tunnel_check = add_basic(
        on_off_check("Tunnel Bear"),
        Rc::new(|cfg| cfg.collect.tunnel_bear_check),
        Rc::new(|cfg, value| cfg.collect.tunnel_bear_check = value),
    );
    let tunnel_baby = add_basic(
        on_off_check("Baby Love"),
        Rc::new(|cfg| cfg.collect.tunnel_bear_baby_check),
        Rc::new(|cfg, value| cfg.collect.tunnel_bear_baby_check = value),
    );
    let coco_check = on_off_check("Coco Crab");
    let snail_check = add_basic(
        on_off_check("Stump Snail"),
        Rc::new(|cfg| cfg.collect.stump_snail_check),
        Rc::new(|cfg, value| cfg.collect.stump_snail_check = value),
    );
    let commando_check = add_basic(
        on_off_check("Commando"),
        Rc::new(|cfg| cfg.collect.commando_check),
        Rc::new(|cfg, value| cfg.collect.commando_check = value),
    );
    // Coco Crab warning.
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let refresh = Rc::clone(&refresh);
        let outer_root = outer.clone();
        coco_check.set_active(config.borrow().collect.coco_crab_check);
        coco_check.connect_toggled(move |cb| {
            if syncing.get() {
                return;
            }
            let enabled = cb.is_active();
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current.collect.coco_crab_check = enabled;
            }
            save_config(&config, account);
            refresh();
            if enabled {
                let parent = outer_root.root().and_downcast::<Window>();
                show_message(
                    parent.as_ref(),
                    "Coconut Crab",
                    "Being able to kill Coco Crab with the macro depends heavily on your hive level, attack, number of bees, and server lag!",
                );
            }
        });
    }
    bosses_grid.attach(&king_check, 0, 1, 1, 1);
    bosses_grid.attach(&king_baby, 1, 1, 1, 1);
    let king_amulet = Button::with_label("Keep Old");
    bosses_grid.attach(&king_amulet, 2, 1, 1, 1);
    bosses_grid.attach(&tunnel_check, 0, 2, 1, 1);
    bosses_grid.attach(&tunnel_baby, 1, 2, 1, 1);
    bosses_grid.attach(&coco_check, 0, 3, 1, 1);
    bosses_grid.attach(&snail_check, 0, 4, 1, 1);
    let shell_amulet = Button::with_label("Keep Old");
    bosses_grid.attach(&shell_amulet, 2, 4, 1, 1);
    bosses_grid.attach(&commando_check, 0, 5, 1, 1);
    // Stump Snail health/time row
    let snail_hp_spin = make_spin(30_000_000.0, 0.0, 30_000_000.0, 1.0, 0);
    let snail_hp_label = Label::new(None);
    let snail_time_button = Button::with_label("15m");
    let snail_row = GtkBox::new(Horizontal, 6);
    snail_row.append(&Label::new(Some("HP:")));
    snail_row.append(&snail_hp_spin);
    snail_row.append(&snail_hp_label);
    snail_row.append(&snail_time_button);
    bosses_box.append(&bosses_grid);
    bosses_box.append(&snail_row);
    // Commando level/health/time row
    let chick_level_spin = make_spin(10.0, 3.0, 25.0, 1.0, 0);
    let chick_hp_spin = make_spin(150_000.0, 0.0, 10_000_000.0, 1.0, 0);
    let chick_hp_label = Label::new(None);
    let chick_time_button = Button::with_label("15m");
    let chick_row = GtkBox::new(Horizontal, 6);
    chick_row.append(&Label::new(Some("Level:")));
    chick_row.append(&chick_level_spin);
    chick_row.append(&Label::new(Some("HP:")));
    chick_row.append(&chick_hp_spin);
    chick_row.append(&chick_hp_label);
    chick_row.append(&chick_time_button);
    bosses_box.append(&chick_row);
    kill_mid.append(&bosses_frame);

    wire_spin(
        &snail_hp_spin,
        &config,
        account,
        &syncing,
        &refresh,
        Rc::new(|cfg, value| {
            cfg.collect.input_snail_health = ((value / 30_000_000.0) * 100.0).clamp(0.0, 100.0);
        }),
    );
    wire_spin(
        &chick_level_spin,
        &config,
        account,
        &syncing,
        &refresh,
        Rc::new(|cfg, value| {
            cfg.collect.chick_level = (value.round() as u32).clamp(3, 25);
        }),
    );
    wire_spin(
        &chick_hp_spin,
        &config,
        account,
        &syncing,
        &refresh,
        Rc::new(|cfg, value| {
            let max = commando_chick_health(cfg.collect.chick_level) as f64;
            cfg.collect.input_chick_health = ((value / max) * 100.0).clamp(0.0, 100.0);
        }),
    );
    // Amulet and time buttons
    for (button, king) in [(&king_amulet, true), (&shell_amulet, false)] {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let getter: ByteGetter = Rc::new(move |cfg| {
            if king {
                cfg.collect.king_beetle_amulet_mode
            } else {
                cfg.collect.shell_amulet_mode
            }
        });
        let setter: ByteSetter = Rc::new(move |cfg, value| {
            if king {
                cfg.collect.king_beetle_amulet_mode = value;
            } else {
                cfg.collect.shell_amulet_mode = value;
            }
        });
        let cfg_clone = Rc::clone(&config);
        let button_clone = button.clone();
        let getter_clone = Rc::clone(&getter);
        let setter_clone = Rc::clone(&setter);
        let syncing_clone = Rc::clone(&syncing);
        let cfg_refresh = Rc::clone(&config);
        let refresh_clone = Rc::clone(&refresh);
        button.connect_clicked(move |_| {
            if syncing_clone.get() {
                return;
            }
            {
                let mut current = cfg_clone.borrow_mut();
                current.merge_disk_boost_runtime(account);
                let next = if getter_clone(&current) == 1 { 3 } else { 1 };
                setter_clone(&mut current, next);
            }
            save_config(&cfg_clone, account);
            let value = getter_clone(&cfg_refresh.borrow());
            button_clone.set_label(if value == 1 { "Keep Old" } else { "Do Nothing" });
            refresh_clone();
        });
    }
    for (button, snail) in [(&snail_time_button, true), (&chick_time_button, false)] {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let button_clone = button.clone();
        let refresh_clone = Rc::clone(&refresh);
        button.connect_clicked(move |_| {
            if syncing.get() {
                return;
            }
            let next = {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                let current_time = if snail {
                    current.collect.snail_time
                } else {
                    current.collect.chick_time
                };
                let next = current_time.cycle(true);
                if snail {
                    current.collect.snail_time = next;
                } else {
                    current.collect.chick_time = next;
                }
                next
            };
            save_config(&config, account);
            button_clone.set_label(next.label());
            refresh_clone();
        });
    }

    // Ant pass buy warning dialog.
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let refresh = Rc::clone(&refresh);
        let outer_root = outer.clone();
        ant_buy_check.set_active(config.borrow().collect.ant_pass_buy_check);
        ant_buy_check.connect_toggled(move |cb| {
            if syncing.get() {
                return;
            }
            let enabled = cb.is_active();
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current.collect.ant_pass_buy_check = enabled;
            }
            save_config(&config, account);
            refresh();
            if enabled {
                let parent = outer_root.root().and_downcast::<Window>();
                show_message(
                    parent.as_ref(),
                    "Ant Pass",
                    "This option will make the macro buy Ant Passes with Tickets when:\n 1. You have no Ant Passes in your inventory.\n 2. The Free Ant Pass Dispenser is under cooldown.\n 3. You have a quest that requires you to kill ants.",
                );
            }
        });
    }

    // Wire basic checks after all UI elements exist.
    for (check, getter, setter) in &basic_checks {
        let getter_clone = Rc::clone(getter);
        let setter_clone = Rc::clone(setter);
        wire_check(
            check,
            &config,
            account,
            &syncing,
            &refresh,
            Rc::new(move |cfg, value| setter_clone(cfg, value)),
        );
        let _ = getter_clone;
    }

    // Build the refresh closure.
    let refresh_impl: RefreshFn = {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let basic_checks = basic_checks.clone();
        let night_check = night_check.clone();
        let beesmas_checks = beesmas_checks.clone();
        let beesmas_frame = beesmas_frame.clone();
        let beesmas_toggle = beesmas_toggle.clone();
        let beesmas_hint = beesmas_hint.clone();
        let mondo_label = mondo_label.clone();
        let mondo_secs = mondo_secs.clone();
        let mondo_secs_label = mondo_secs_label.clone();
        let mondo_loot_label = mondo_loot_label.clone();
        let mld_label = mld_label.clone();
        let mld_left = mld_left.clone();
        let mld_right = mld_right.clone();
        let mondo_left = mondo_left.clone();
        let mondo_right = mondo_right.clone();
        let apa_label = apa_label.clone();
        let apa_left = apa_left.clone();
        let apa_right = apa_right.clone();
        let ant_buy_check = ant_buy_check.clone();
        let select_all = select_all.clone();
        let bug_checks = bug_checks.clone();
        let bug_interrupt = bug_interrupt.clone();
        let respawn_spin = respawn_spin.clone();
        let respawn_percent = respawn_percent.clone();
        let stinger_check = stinger_check.clone();
        let daily_check = daily_check.clone();
        let stinger_field_checks = stinger_field_checks.clone();
        let coco_check = coco_check.clone();
        let snail_hp_spin = snail_hp_spin.clone();
        let snail_hp_label = snail_hp_label.clone();
        let snail_time_button = snail_time_button.clone();
        let chick_level_spin = chick_level_spin.clone();
        let chick_hp_spin = chick_hp_spin.clone();
        let chick_hp_label = chick_hp_label.clone();
        let chick_time_button = chick_time_button.clone();
        let king_amulet = king_amulet.clone();
        let shell_amulet = shell_amulet.clone();
        Rc::new(move || {
            syncing.set(true);
            let current = config.borrow().clone();
            for (check, getter, _) in &basic_checks {
                let value = getter(&current);
                if check.is_active() != value {
                    check.set_active(value);
                }
            }
            night_check.set_active(current.collect.night_memory_match_check);
            let _ = &bug_checks;
            respawn_spin.set_value(current.collect.monster_respawn_time as f64);
            respawn_percent.set_text(&format!(
                "–       {}%",
                current.collect.monster_respawn_time
            ));
            mondo_label.set_text(current.collect.mondo_action.as_str());
            let show_secs = current.collect.mondo_action == MondoAction::Buff;
            let show_loot = current.collect.mondo_action == MondoAction::Kill;
            mondo_secs.set_value(current.collect.mondo_secs as f64);
            mondo_secs.set_visible(show_secs);
            mondo_secs_label.set_visible(show_secs);
            mondo_loot_label.set_visible(show_loot);
            mld_label.set_visible(show_loot);
            mld_left.set_visible(show_loot);
            mld_right.set_visible(show_loot);
            mld_label.set_text(current.collect.mondo_loot_direction.as_str());
            mondo_left.set_sensitive(current.collect.mondo_buff_check);
            mondo_right.set_sensitive(current.collect.mondo_buff_check);
            apa_label.set_text(current.collect.ant_pass_action.as_str());
            apa_left.set_sensitive(current.collect.ant_pass_check);
            apa_right.set_sensitive(current.collect.ant_pass_check);
            ant_buy_check.set_active(current.collect.ant_pass_buy_check);
            ant_buy_check.set_sensitive(current.collect.ant_pass_check);
            let beesmas = current.collect.beesmas_active;
            beesmas_frame.set_label(Some(if beesmas {
                "Beesmas (Active)"
            } else {
                "Beesmas (Inactive)"
            }));
            beesmas_toggle.set_label(if beesmas {
                "Disable Beesmas"
            } else {
                "Enable Beesmas (Manual)"
            });
            beesmas_hint.set_visible(!beesmas);
            for check in &beesmas_checks {
                check.set_sensitive(beesmas);
            }
            select_all.set_active(
                current.collect.bugrun_interrupt_check
                    && current.collect.bugrun_ladybugs_check
                    && current.collect.bugrun_ladybugs_loot
                    && current.collect.bugrun_rhino_beetles_check
                    && current.collect.bugrun_rhino_beetles_loot
                    && current.collect.bugrun_spider_check
                    && current.collect.bugrun_spider_loot
                    && current.collect.bugrun_mantis_check
                    && current.collect.bugrun_mantis_loot
                    && current.collect.bugrun_scorpions_check
                    && current.collect.bugrun_scorpions_loot
                    && current.collect.bugrun_werewolf_check
                    && current.collect.bugrun_werewolf_loot,
            );
            bug_interrupt.set_active(current.collect.bugrun_interrupt_check);
            stinger_check.set_active(current.collect.stinger_check);
            daily_check.set_active(current.collect.stinger_daily_bonus_check);
            daily_check.set_sensitive(current.collect.stinger_check);
            for check in &stinger_field_checks {
                check.set_sensitive(current.collect.stinger_check);
            }
            for (check, value) in stinger_field_checks.iter().zip([
                current.collect.stinger_clover_check,
                current.collect.stinger_spider_check,
                current.collect.stinger_cactus_check,
                current.collect.stinger_rose_check,
                current.collect.stinger_mountain_top_check,
                current.collect.stinger_pepper_check,
            ]) {
                if check.is_active() != value {
                    check.set_active(value);
                }
            }
            coco_check.set_active(current.collect.coco_crab_check);
            snail_hp_spin
                .set_value((30_000_000.0 * current.collect.input_snail_health / 100.0).round());
            snail_hp_label.set_text(&format!("{:.2}%", current.collect.input_snail_health));
            snail_time_button.set_label(current.collect.snail_time.label());
            chick_level_spin.set_value(current.collect.chick_level as f64);
            let max = commando_chick_health(current.collect.chick_level) as f64;
            chick_hp_spin.set_value((max * current.collect.input_chick_health / 100.0).round());
            chick_hp_label.set_text(&format!("{:.2}%", current.collect.input_chick_health));
            chick_time_button.set_label(current.collect.chick_time.label());
            king_amulet.set_label(if current.collect.king_beetle_amulet_mode == 1 {
                "Keep Old"
            } else {
                "Do Nothing"
            });
            shell_amulet.set_label(if current.collect.shell_amulet_mode == 1 {
                "Keep Old"
            } else {
                "Do Nothing"
            });
            syncing.set(false);
        })
    };
    *refresh_holder.borrow_mut() = Some(Rc::clone(&refresh_impl));
    refresh_impl();

    // Wire header buttons.
    for (button, right) in [
        (&mondo_left, false),
        (&mondo_right, true),
        (&mld_left, false),
        (&mld_right, true),
        (&apa_left, false),
        (&apa_right, true),
    ] {
        let button_name = if std::ptr::eq(button, &mondo_left) || std::ptr::eq(button, &mondo_right)
        {
            "mondo"
        } else if std::ptr::eq(button, &mld_left) || std::ptr::eq(button, &mld_right) {
            "loot"
        } else {
            "ant"
        };
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        button.connect_clicked(move |_| {
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                match button_name {
                    "mondo" => {
                        let action = current.collect.mondo_action;
                        let index = MondoAction::ALL
                            .iter()
                            .position(|value| *value == action)
                            .unwrap_or(0);
                        let len = MondoAction::ALL.len();
                        let next = if right {
                            (index + 1) % len
                        } else {
                            (index + len - 1) % len
                        };
                        current.collect.mondo_action = MondoAction::ALL[next];
                    }
                    "loot" => {
                        let direction = current.collect.mondo_loot_direction;
                        let index = MondoLootDirection::ALL
                            .iter()
                            .position(|value| *value == direction)
                            .unwrap_or(2);
                        let len = MondoLootDirection::ALL.len();
                        let next = if right {
                            (index + 1) % len
                        } else {
                            (index + len - 1) % len
                        };
                        current.collect.mondo_loot_direction = MondoLootDirection::ALL[next];
                    }
                    _ => {
                        let action = current.collect.ant_pass_action;
                        current.collect.ant_pass_action = if action == AntPassAction::Pass {
                            AntPassAction::Challenge
                        } else {
                            AntPassAction::Pass
                        };
                    }
                }
            }
            save_config(&config, account);
            refresh();
        });
    }

    // MondoSecs spin.
    wire_spin(
        &mondo_secs,
        &config,
        account,
        &syncing,
        &refresh,
        Rc::new(|cfg, value| cfg.collect.mondo_secs = (value.round() as u32).clamp(1, 999)),
    );

    sub_stack.add_titled(&collect_page_scroll, Some("collect"), "Collect");
    sub_stack.add_titled(&kill_scroll, Some("kill"), "Kill");
    outer.append(&sub_stack);
    outer
}

fn open_memory_match_options_dialog(
    parent: Option<&Window>,
    account: u32,
    config: ConfigRef,
    _refresh: RefreshFn,
) {
    let window = Window::builder()
        .title("Memory Match Options")
        .modal(true)
        .default_width(760)
        .default_height(520)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let intro = Label::new(Some(
        "Enable the option below to stop gathering when a Memory Match is ready.\nNight Memory Match will always interrupt gathering, even if this option is disabled, so that it jumps on the Moons during nighttime.",
    ));
    intro.set_wrap(true);
    intro.set_halign(Start);
    content.append(&intro);
    let interrupt = CheckButton::with_label("Allow Gather Interrupt");
    interrupt.set_halign(Start);
    interrupt.set_active(config.borrow().collect.memory_match_interrupt_check);
    {
        let config = Rc::clone(&config);
        interrupt.connect_toggled(move |check| {
            let mut current = config.borrow_mut();
            current.merge_disk_boost_runtime(account);
            current.collect.memory_match_interrupt_check = check.is_active();
            drop(current);
            save_config(&config, account);
        });
    }
    content.append(&interrupt);
    let note = Label::new(Some(
        "Pick the items you do NOT want to match in Memory Match games below!\nThe macro will IGNORE these items and look for every other item.\nRare items like Mythic Egg that aren't on this list will always be looked for.\nClick on the item names to configure settings for each Memory Match!",
    ));
    note.set_wrap(true);
    note.set_halign(Start);
    content.append(&note);
    let scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .build();
    let grid = Grid::builder().column_spacing(12).row_spacing(4).build();
    for (index, item) in MEMORY_MATCH_ITEMS.iter().enumerate() {
        let row = GtkBox::new(Horizontal, 4);
        let check = CheckButton::new();
        let value = config.borrow().collect.match_ignores.get(index);
        check.set_active(value != 0);
        check.set_inconsistent(value != 0 && value != item.games);
        let label = Button::with_label(item.label);
        label.add_css_class("flat");
        row.append(&check);
        row.append(&label);
        // Item checkbox toggles all games.
        {
            let config = Rc::clone(&config);
            let check_clone = check.clone();
            let games = item.games;
            check.connect_toggled(move |cb| {
                let enabled = cb.is_active();
                cb.set_inconsistent(false);
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current
                    .collect
                    .match_ignores
                    .set(index, if enabled { games } else { 0 });
                drop(current);
                save_config(&config, account);
                let _ = &check_clone;
            });
        }
        // Per-game sub-dialog.
        {
            let window = window.clone();
            let config = Rc::clone(&config);
            let check = check.clone();
            let item_label = item.label;
            let games = item.games;
            label.connect_clicked(move |_| {
                let sub = Window::builder()
                    .title(format!("Ignore {item_label}"))
                    .modal(true)
                    .default_width(320)
                    .build();
                sub.set_transient_for(Some(&window));
                let sub_content = GtkBox::builder()
                    .orientation(Vertical)
                    .spacing(6)
                    .margin_top(10)
                    .margin_bottom(10)
                    .margin_start(10)
                    .margin_end(10)
                    .build();
                let text = Label::new(Some(&format!(
                    "Choose the Memory Match games you want to ignore {item_label} for:"
                )));
                text.set_wrap(true);
                sub_content.append(&text);
                for game in MemoryMatchGame::ALL {
                    let game_check = CheckButton::with_label(game.as_str());
                    game_check.set_halign(Start);
                    let bit = game.bit();
                    let enabled_for_game = games & bit != 0;
                    game_check.set_sensitive(enabled_for_game);
                    let current_value = config.borrow().collect.match_ignores.get(index);
                    game_check.set_active(current_value & bit != 0);
                    let config = Rc::clone(&config);
                    let check = check.clone();
                    let item_check = check.clone();
                    game_check.connect_toggled(move |cb| {
                        if !enabled_for_game {
                            return;
                        }
                        let mut current = config.borrow_mut();
                        current.merge_disk_boost_runtime(account);
                        let mut value = current.collect.match_ignores.get(index);
                        if cb.is_active() {
                            value |= bit;
                        } else {
                            value &= !bit;
                        }
                        current.collect.match_ignores.set(index, value);
                        drop(current);
                        save_config(&config, account);
                        let value = config.borrow().collect.match_ignores.get(index);
                        item_check.set_active(value != 0);
                        item_check.set_inconsistent(value != 0 && value != games);
                    });
                    sub_content.append(&game_check);
                }
                sub.set_child(Some(&sub_content));
                sub.present();
            });
        }
        grid.attach(&row, (index % 3) as i32, (index / 3) as i32, 1, 1);
    }
    scroll.set_child(Some(&grid));
    content.append(&scroll);
    window.set_child(Some(&content));
    window.present();
}

fn build_blender_config(account: u32, root_box: &GtkBox) -> Frame {
    let (frame, content) = section("Blender");
    let columns = GtkBox::new(Horizontal, 16);
    let mut data_labels = Vec::new();
    let mut item_labels = Vec::new();
    let mut buttons = Vec::new();
    for _ in 0..3 {
        let column = GtkBox::new(Vertical, 4);
        let data = Label::new(None);
        data.set_halign(Start);
        let item = Label::new(None);
        item.set_halign(Start);
        let button = Button::with_label("Add");
        column.append(&data);
        column.append(&item);
        column.append(&button);
        columns.append(&column);
        data_labels.push(data);
        item_labels.push(item);
        buttons.push(button);
    }
    content.append(&columns);

    let refresh: RefreshFn = {
        let data_labels = data_labels.clone();
        let item_labels = item_labels.clone();
        let buttons = buttons.clone();
        Rc::new(move || {
            refresh_blender_panel(account, &data_labels, &item_labels, &buttons);
        })
    };
    refresh();
    {
        let refresh = Rc::clone(&refresh);
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            refresh();
            glib::ControlFlow::Continue
        });
    }

    for (slot, button) in buttons.iter().enumerate() {
        let refresh_button = Rc::clone(&refresh);
        let root = root_box.clone();
        button.connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender[slot].item.is_none() {
                let parent = root.root().and_downcast::<Window>();
                open_add_blender_dialog(
                    parent.as_ref(),
                    account,
                    slot,
                    Rc::clone(&refresh_button),
                    &BlenderItem::ALL,
                );
            } else {
                if state.blender_clear(slot)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Blender settings: {error:#}");
                }
                refresh_button();
            }
        });
    }
    frame
}

fn refresh_blender_panel(
    account: u32,
    data_labels: &[Label],
    item_labels: &[Label],
    buttons: &[Button],
) {
    let state = BlenderShrineState::load(account);
    for slot in 0..3 {
        let entry = &state.blender[slot];
        let data = match entry.item {
            Some(_) => format!(
                "({}) [{}]",
                entry.amount,
                match entry.index {
                    RepeatLimit::Infinite => "∞".to_owned(),
                    RepeatLimit::Count(value) => value.to_string(),
                }
            ),
            None => "(0) [1]".to_owned(),
        };
        if let Some(label) = data_labels.get(slot) {
            label.set_text(&data);
        }
        if let Some(label) = item_labels.get(slot) {
            label.set_text(entry.item.map(BlenderItem::label).unwrap_or("No Item"));
        }
        if let Some(button) = buttons.get(slot) {
            button.set_label(if entry.item.is_none() { "Add" } else { "Clear" });
        }
    }
}

pub(crate) fn open_add_blender_dialog(
    parent: Option<&Window>,
    account: u32,
    slot_index: usize,
    refresh: RefreshFn,
    items: &[BlenderItem],
) {
    let window = Window::builder()
        .title(format!("Add Blender Item to Slot {}", slot_index + 1))
        .modal(true)
        .default_width(320)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let item_combo = ComboBoxText::new();
    for &item in items {
        item_combo.append(Some(item.as_str()), item.label());
    }
    item_combo.set_active_id(items.first().map(|item| item.as_str()));
    content.append(&labeled_row("Item", &item_combo));

    let amount = spin_with_default(1.0, 1.0, 999.0);
    content.append(&labeled_row("Amount", &amount));
    let repeat = spin_with_default(1.0, 1.0, 999.0);
    content.append(&labeled_row("Repeat", &repeat));
    let infinite = CheckButton::with_label("Infinite");
    {
        let repeat = repeat.clone();
        infinite.connect_toggled(move |check| repeat.set_sensitive(!check.is_active()));
    }
    content.append(&infinite);

    let error_label = Label::new(Some(""));
    error_label.set_halign(Start);
    content.append(&error_label);
    let add_button = Button::with_label(&format!("Add to Slot {}", slot_index + 1));
    content.append(&add_button);
    {
        let window = window.clone();
        let item_combo = item_combo.clone();
        let amount = amount.clone();
        let repeat = repeat.clone();
        let infinite = infinite.clone();
        let error_label = error_label.clone();
        add_button.connect_clicked(move |_| {
            let Some(item) = item_combo
                .active_id()
                .and_then(|id| BlenderItem::parse(&id))
            else {
                error_label.set_text("Choose an item");
                return;
            };
            let index = if infinite.is_active() {
                RepeatLimit::Infinite
            } else {
                RepeatLimit::Count(repeat.value() as u32)
            };
            let mut state = BlenderShrineState::load(account);
            if !state.add_blender_slot(slot_index, item, amount.value() as u32, index) {
                error_label.set_text("Could not add item");
                return;
            }
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save Blender settings: {error:#}");
                error_label.set_text("Could not save settings");
                return;
            }
            refresh();
            window.close();
        });
    }
    window.set_child(Some(&content));
    window.present();
}
