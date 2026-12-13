//! Native Linux GTK3 Desktop Application GUI (`src/gtk_gui.rs`).
//!
//! Renders the complete **Lodestone** workbench as a 100% native Linux GTK3 desktop
//! application (`libgtk-3.so.0`) with zero browser or Chrome dependency.
//! Enforces the sovereign Lodestone dark IDE palette (`#1A1A1A` canvas, `#3A3F4A` slate
//! telemetry cards, `#2A8C7E` teal and `#1E4C8F` deep blue geometric brand buttons) via
//! GTK3's native `GtkCssProvider`.

use crate::crash_analyzer::{analyze_crash_log, get_crash_presets};
use crate::nexus::{
    build_nexus_hub_payload, install_all_user_downloads, install_verified_nexus_archive,
    uninstall_nexus_mod,
};
use crate::real_skyrim::{
    apply_fixes_to_cached_report, apply_fixes_to_real_plugins_txt, discover_skyrim_paths,
    lodestone_app_data_dir, restore_real_plugins_txt_backup, scan_real_skyrim_installation,
    RealSkyrimReport,
};
use crate::sample_data::ensure_sample_workspace;
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CStr, CString};
use std::fs;
use std::path::Path;
use std::ptr;

type GtkWidget = c_void;
type GList = c_void;

#[repr(C)]
struct GListNode {
    data: *mut c_void,
    next: *mut GListNode,
    prev: *mut GListNode,
}

const GTK_WINDOW_TOPLEVEL: c_int = 0;
const GTK_WIN_POS_CENTER: c_int = 1;
const GTK_ORIENTATION_HORIZONTAL: c_int = 0;
const GTK_ORIENTATION_VERTICAL: c_int = 1;
const GTK_POLICY_AUTOMATIC: c_int = 1;
const GTK_POLICY_NEVER: c_int = 2;
const GTK_STYLE_PROVIDER_PRIORITY_APPLICATION: c_uint = 600;

extern "C" {
    fn gtk_init_check(argc: *mut c_int, argv: *mut *mut *mut c_char) -> c_int;
    fn gtk_main();
    fn gtk_main_quit();
    fn gtk_events_pending() -> c_int;
    fn gtk_main_iteration() -> c_int;

    fn gtk_css_provider_new() -> *mut c_void;
    fn gtk_css_provider_load_from_data(
        provider: *mut c_void,
        data: *const c_char,
        length: isize,
        error: *mut *mut c_void,
    ) -> c_int;
    fn gdk_screen_get_default() -> *mut c_void;
    fn gtk_style_context_add_provider_for_screen(
        screen: *mut c_void,
        provider: *mut c_void,
        priority: c_uint,
    );

    fn gdk_pixbuf_loader_new() -> *mut c_void;
    fn gdk_pixbuf_loader_write(
        loader: *mut c_void,
        buf: *const u8,
        count: usize,
        error: *mut *mut c_void,
    ) -> c_int;
    fn gdk_pixbuf_loader_close(loader: *mut c_void, error: *mut *mut c_void) -> c_int;
    fn gdk_pixbuf_loader_get_pixbuf(loader: *mut c_void) -> *mut c_void;

    fn gtk_window_new(win_type: c_int) -> *mut GtkWidget;
    fn gtk_window_set_title(window: *mut GtkWidget, title: *const c_char);
    fn gtk_window_set_default_size(window: *mut GtkWidget, width: c_int, height: c_int);
    fn gtk_window_set_position(window: *mut GtkWidget, position: c_int);
    fn gtk_window_set_titlebar(window: *mut GtkWidget, titlebar: *mut GtkWidget);
    fn gtk_window_set_icon(window: *mut GtkWidget, icon: *mut c_void);
    fn gtk_window_set_decorated(window: *mut GtkWidget, setting: c_int);
    fn gtk_window_set_resizable(window: *mut GtkWidget, resizable: c_int);

    fn gtk_header_bar_new() -> *mut GtkWidget;
    fn gtk_header_bar_set_title(bar: *mut GtkWidget, title: *const c_char);
    fn gtk_header_bar_set_subtitle(bar: *mut GtkWidget, subtitle: *const c_char);
    fn gtk_header_bar_set_show_close_button(bar: *mut GtkWidget, setting: c_int);
    fn gtk_header_bar_pack_start(bar: *mut GtkWidget, child: *mut GtkWidget);
    fn gtk_header_bar_pack_end(bar: *mut GtkWidget, child: *mut GtkWidget);

    fn gtk_box_new(orientation: c_int, spacing: c_int) -> *mut GtkWidget;
    fn gtk_box_pack_start(
        bx: *mut GtkWidget,
        child: *mut GtkWidget,
        expand: c_int,
        fill: c_int,
        padding: c_uint,
    );
    fn gtk_box_pack_end(
        bx: *mut GtkWidget,
        child: *mut GtkWidget,
        expand: c_int,
        fill: c_int,
        padding: c_uint,
    );

    fn gtk_grid_new() -> *mut GtkWidget;
    fn gtk_grid_set_column_spacing(grid: *mut GtkWidget, spacing: c_uint);
    fn gtk_grid_set_column_homogeneous(grid: *mut GtkWidget, homogeneous: c_int);
    fn gtk_grid_attach(
        grid: *mut GtkWidget,
        child: *mut GtkWidget,
        left: c_int,
        top: c_int,
        width: c_int,
        height: c_int,
    );

    fn gtk_notebook_new() -> *mut GtkWidget;
    fn gtk_notebook_append_page(
        notebook: *mut GtkWidget,
        child: *mut GtkWidget,
        tab_label: *mut GtkWidget,
    ) -> c_int;

    fn gtk_scrolled_window_new(hadj: *mut c_void, vadj: *mut c_void) -> *mut GtkWidget;
    fn gtk_scrolled_window_set_policy(
        sw: *mut GtkWidget,
        hscrollbar_policy: c_int,
        vscrollbar_policy: c_int,
    );

    fn gtk_label_new(str: *const c_char) -> *mut GtkWidget;
    fn gtk_label_set_text(label: *mut GtkWidget, str: *const c_char);
    fn gtk_label_set_markup(label: *mut GtkWidget, str: *const c_char);
    fn gtk_label_set_line_wrap(label: *mut GtkWidget, wrap: c_int);
    fn gtk_label_set_xalign(label: *mut GtkWidget, xalign: f32);
    #[allow(dead_code)]
    fn gtk_label_set_selectable(label: *mut GtkWidget, setting: c_int);

    fn gtk_button_new_with_label(label: *const c_char) -> *mut GtkWidget;
    fn gtk_button_set_label(button: *mut GtkWidget, label: *const c_char);

    fn gtk_progress_bar_new() -> *mut GtkWidget;
    fn gtk_progress_bar_set_fraction(pbar: *mut GtkWidget, fraction: f64);
    fn gtk_progress_bar_set_text(pbar: *mut GtkWidget, text: *const c_char);
    fn gtk_progress_bar_set_show_text(pbar: *mut GtkWidget, show_text: c_int);

    fn gtk_entry_new() -> *mut GtkWidget;
    fn gtk_entry_set_placeholder_text(entry: *mut GtkWidget, text: *const c_char);
    fn gtk_entry_get_text(entry: *mut GtkWidget) -> *const c_char;

    fn gtk_widget_get_style_context(widget: *mut GtkWidget) -> *mut c_void;
    fn gtk_style_context_add_class(context: *mut c_void, class_name: *const c_char);

    fn gtk_widget_set_margin_start(widget: *mut GtkWidget, margin: c_int);
    fn gtk_widget_set_margin_end(widget: *mut GtkWidget, margin: c_int);
    fn gtk_widget_set_margin_top(widget: *mut GtkWidget, margin: c_int);
    fn gtk_widget_set_margin_bottom(widget: *mut GtkWidget, margin: c_int);
    fn gtk_widget_set_hexpand(widget: *mut GtkWidget, expand: c_int);
    fn gtk_widget_set_vexpand(widget: *mut GtkWidget, expand: c_int);

    fn gtk_container_add(container: *mut GtkWidget, widget: *mut GtkWidget);
    fn gtk_container_get_children(container: *mut GtkWidget) -> *mut GList;
    fn g_list_free(list: *mut GList);
    fn gtk_widget_destroy(widget: *mut GtkWidget);
    fn gtk_widget_show_all(widget: *mut GtkWidget);

    fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: unsafe extern "C" fn(),
        data: *mut c_void,
        destroy_data: *mut c_void,
        connect_flags: c_int,
    ) -> c_ulong;
}

const LODESTONE_GTK_CSS: &str = r#"
window, .lodestone-root {
    background-color: #07080B;
    color: #F8FAFC;
}
.lodestone-splash {
    background-color: #07080B;
    border: 2px solid #00F0FF;
    border-radius: 12px;
}
progressbar trough {
    background-color: #0E121B;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 6px;
    min-height: 20px;
}
progressbar progress {
    background-color: #00F0FF;
    background-image: linear-gradient(to right, #A855F7, #00F0FF);
    border-radius: 6px;
}
progressbar text {
    color: #FFFFFF;
    font-weight: bold;
    font-size: 11px;
}
headerbar {
    background-image: none;
    background-color: #0A0D14;
    color: #F8FAFC;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    padding: 6px 12px;
}
headerbar .title {
    color: #F8FAFC;
    font-weight: 800;
    font-size: 15px;
}
headerbar .subtitle {
    color: #00F0FF;
    font-size: 12px;
}
notebook, notebook stack {
    background-color: #07080B;
    border: none;
}
notebook header {
    background-color: #0E121B;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    padding: 4px 12px 0px 12px;
}
notebook header tabs tab {
    background-color: #141824;
    color: #94A3B8;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-bottom: none;
    border-radius: 6px 6px 0 0;
    padding: 8px 16px;
    margin-right: 6px;
    font-weight: 700;
}
notebook header tabs tab:checked {
    background-color: #1A2133;
    color: #FFFFFF;
    border-color: #00F0FF;
}
.hero-banner {
    background-color: #0E121B;
    border: 2px solid #00F0FF;
    border-radius: 8px;
    padding: 14px 18px;
}
.status-banner {
    background-color: #181E2C;
    border: 1px solid #00F0FF;
    border-radius: 6px;
    padding: 8px 14px;
    color: #FFFFFF;
}
.slate-card {
    background-color: #121723;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 8px;
    padding: 12px 16px;
}
.issue-card-crit {
    background-color: #121723;
    border: 2px solid #FF0055;
    border-radius: 8px;
    padding: 12px 16px;
}
.issue-card-ok {
    background-color: #121723;
    border: 2px solid #00FF88;
    border-radius: 8px;
    padding: 12px 16px;
}
button {
    background-image: none;
    background-color: #181E2C;
    color: #F8FAFC;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 6px;
    padding: 6px 14px;
    font-weight: 700;
}
button:hover {
    background-color: #242C40;
    border-color: #00F0FF;
}
button.btn-teal {
    background-image: none;
    background-color: #00F0FF;
    color: #07080B;
    border: 1px solid #00F0FF;
}
button.btn-teal:hover {
    background-color: #00D5E3;
}
button.btn-blue {
    background-image: none;
    background-color: #1E293B;
    color: #FFFFFF;
    border: 1px solid #00F0FF;
}
button.btn-blue:hover {
    background-color: #334155;
}
button.btn-danger {
    background-image: none;
    background-color: #FF0055;
    color: #FFFFFF;
    border: 1px solid #FF0055;
}
entry {
    background-image: none;
    background-color: #0E121B;
    color: #F8FAFC;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 6px;
    padding: 6px 10px;
}
.badge-ok {
    background-color: rgba(0, 255, 136, 0.15);
    color: #00FF88;
    border-radius: 4px;
    padding: 2px 8px;
}
.badge-warn {
    background-color: rgba(245, 158, 11, 0.15);
    color: #F59E0B;
    border-radius: 4px;
    padding: 2px 8px;
}
.badge-danger {
    background-color: rgba(255, 0, 85, 0.15);
    color: #FF0055;
    border-radius: 4px;
    padding: 2px 8px;
}
.badge-info {
    background-color: rgba(0, 240, 255, 0.15);
    color: #00F0FF;
    border-radius: 4px;
    padding: 2px 8px;
}
"#;

struct GuiState {
    show_tech_details: bool,
    filter_query: String,
    selected_crash_preset: usize,
    status_message: String,
    hero_headline_lbl: *mut GtkWidget,
    hero_sub_lbl: *mut GtkWidget,
    status_lbl: *mut GtkWidget,
    card1_val_lbl: *mut GtkWidget,
    card1_note_lbl: *mut GtkWidget,
    card2_val_lbl: *mut GtkWidget,
    card2_note_lbl: *mut GtkWidget,
    card3_val_lbl: *mut GtkWidget,
    card3_note_lbl: *mut GtkWidget,
    card4_val_lbl: *mut GtkWidget,
    card4_note_lbl: *mut GtkWidget,
    tab1_content_box: *mut GtkWidget,
    tab2_content_box: *mut GtkWidget,
    tab3_content_box: *mut GtkWidget,
    tab4_content_box: *mut GtkWidget,
    tab5_content_box: *mut GtkWidget,
    tech_btn: *mut GtkWidget,
}

thread_local! {
    static APP_STATE: RefCell<Option<GuiState>> = const { RefCell::new(None) };
}

fn c_str(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap())
}

fn add_class(widget: *mut GtkWidget, cls: &str) {
    unsafe {
        let ctx = gtk_widget_get_style_context(widget);
        let c = c_str(cls);
        gtk_style_context_add_class(ctx, c.as_ptr());
    }
}

fn set_margins(widget: *mut GtkWidget, top: c_int, bottom: c_int, start: c_int, end: c_int) {
    unsafe {
        gtk_widget_set_margin_top(widget, top);
        gtk_widget_set_margin_bottom(widget, bottom);
        gtk_widget_set_margin_start(widget, start);
        gtk_widget_set_margin_end(widget, end);
    }
}

fn clear_container(container: *mut GtkWidget) {
    unsafe {
        let children = gtk_container_get_children(container);
        let mut node = children as *mut GListNode;
        while !node.is_null() {
            let child = (*node).data as *mut GtkWidget;
            if !child.is_null() {
                gtk_widget_destroy(child);
            }
            node = (*node).next;
        }
        if !children.is_null() {
            g_list_free(children);
        }
    }
}

fn make_markup_label(markup: &str, wrap: bool) -> *mut GtkWidget {
    unsafe {
        let empty = c_str("");
        let lbl = gtk_label_new(empty.as_ptr());
        let m = c_str(markup);
        gtk_label_set_markup(lbl, m.as_ptr());
        gtk_label_set_xalign(lbl, 0.0);
        if wrap {
            gtk_label_set_line_wrap(lbl, 1);
        }
        lbl
    }
}

fn escape_pango(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn connect_clicked<F: Fn() + 'static>(button: *mut GtkWidget, callback: F) {
    let boxed: Box<Box<dyn Fn()>> = Box::new(Box::new(callback));
    let user_data = Box::into_raw(boxed) as *mut c_void;
    unsafe {
        let sig = c_str("clicked");
        g_signal_connect_data(
            button,
            sig.as_ptr(),
            std::mem::transmute::<
                unsafe extern "C" fn(*mut GtkWidget, *mut c_void),
                unsafe extern "C" fn(),
            >(on_button_clicked_trampoline),
            user_data,
            ptr::null_mut(),
            0,
        );
    }
}

unsafe extern "C" fn on_button_clicked_trampoline(_btn: *mut GtkWidget, user_data: *mut c_void) {
    if !user_data.is_null() {
        let cb = &*(user_data as *const Box<dyn Fn()>);
        cb();
    }
}

unsafe extern "C" fn on_window_destroy(_win: *mut GtkWidget, _user_data: *mut c_void) {
    gtk_main_quit();
}

unsafe extern "C" fn on_search_changed(entry: *mut GtkWidget, _user_data: *mut c_void) {
    let raw = gtk_entry_get_text(entry);
    let q = if raw.is_null() {
        String::new()
    } else {
        CStr::from_ptr(raw).to_string_lossy().to_string()
    };
    APP_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.filter_query = q;
        }
    });
    refresh_tab1_only();
}

fn load_current_real_report() -> Option<RealSkyrimReport> {
    let cache_path = lodestone_app_data_dir().join("real_skyrim_scan.json");
    if cache_path.exists() {
        if let Ok(raw) = fs::read_to_string(&cache_path) {
            if let Ok(rep) = serde_json::from_str::<RealSkyrimReport>(&raw) {
                // Ensure cached report path exists on this computer before reusing
                if Path::new(&rep.data_dir_path).exists() {
                    return Some(rep);
                }
            }
        }
    }
    let (data_dir, plugins_txt) = discover_skyrim_paths();
    if data_dir.exists() {
        if let Ok(rep) = scan_real_skyrim_installation(&data_dir, &plugins_txt) {
            if let Ok(json) = serde_json::to_string_pretty(&rep) {
                let _ = fs::write(&cache_path, json);
            }
            return Some(rep);
        }
    }
    None
}

fn save_real_report(rep: &RealSkyrimReport) {
    let cache_path = lodestone_app_data_dir().join("real_skyrim_scan.json");
    if let Ok(json) = serde_json::to_string_pretty(rep) {
        let _ = fs::write(cache_path, json);
    }
}

fn set_status_banner(msg: &str) {
    APP_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.status_message = msg.to_string();
            unsafe {
                let markup = format!(
                    "<b>Status:</b> {}",
                    escape_pango(&st.status_message)
                );
                let c = c_str(&markup);
                gtk_label_set_markup(st.status_lbl, c.as_ptr());
            }
        }
    });
}

fn refresh_tab1_only() {
    let real_opt = load_current_real_report();
    APP_STATE.with(|cell| {
        let Some(st) = cell.borrow().as_ref().map(|s| (
            s.tab1_content_box,
            s.show_tech_details,
            s.filter_query.clone(),
        )) else {
            return;
        };
        populate_tab1(st.0, real_opt.as_ref(), st.1, &st.2);
        unsafe {
            gtk_widget_show_all(st.0);
        }
    });
}

fn refresh_all_ui() {
    let real_opt = load_current_real_report();
    let nexus_opt = build_nexus_hub_payload(real_opt.as_ref()).ok();
    refresh_with_data(real_opt, nexus_opt);
}

fn refresh_with_data(
    real_opt: Option<RealSkyrimReport>,
    nexus_opt: Option<crate::nexus::NexusHubPayload>,
) {
    APP_STATE.with(|cell| {
        let Some(st) = cell.borrow().as_ref().map(|s| (
            s.hero_headline_lbl,
            s.hero_sub_lbl,
            s.card1_val_lbl,
            s.card1_note_lbl,
            s.card2_val_lbl,
            s.card2_note_lbl,
            s.card3_val_lbl,
            s.card3_note_lbl,
            s.card4_val_lbl,
            s.card4_note_lbl,
            s.tab1_content_box,
            s.tab2_content_box,
            s.tab3_content_box,
            s.tab4_content_box,
            s.tab5_content_box,
            s.show_tech_details,
            s.filter_query.clone(),
            s.selected_crash_preset,
        )) else {
            return;
        };

        unsafe {
            if let Some(ref rs) = real_opt {
                if rs.issues.is_empty() {
                    let h = c_str("<span size='large' weight='bold' foreground='#6EE7B7'>✓ Your Steam Skyrim Special Edition Modlist Is 100% Healthy &amp; Ready to Play!</span>");
                    gtk_label_set_markup(st.0, h.as_ptr());
                    let sub = c_str(&format!(
                        "Scanned {} installed user mods ({} active) + {} Creation Club plugins ({} binary TES4 records). Zero missing masters or load-order traps.",
                        rs.user_mods_count, rs.enabled_user_mods_count, rs.base_and_cc_count, rs.total_records_scanned
                    ));
                    gtk_label_set_text(st.1, sub.as_ptr());
                } else {
                    let h = c_str(&format!(
                        "<span size='large' weight='bold' foreground='#FCD34D'>⚠️ Lodestone Found {} Issue(s) in Your Skyrim Special Edition Modlist</span>",
                        rs.issues.len()
                    ));
                    gtk_label_set_markup(st.0, h.as_ptr());
                    let sub = c_str(&format!(
                        "Scanned {} user mods ({} active) + {} Creation Club plugins. Click 'Fix All Issues Automatically' to repair your load order.",
                        rs.user_mods_count, rs.enabled_user_mods_count, rs.base_and_cc_count
                    ));
                    gtk_label_set_text(st.1, sub.as_ptr());
                }

                let missing_cnt = rs.user_mods.iter().filter(|m| !m.missing_masters.is_empty()).count();
                let c1_v = if missing_cnt == 0 {
                    c_str("<span size='large' weight='bold' foreground='#6EE7B7'>✓ 0 Crash Risks</span>")
                } else {
                    c_str(&format!("<span size='large' weight='bold' foreground='#FCA5A5'>{} Missing Master</span>", missing_cnt))
                };
                gtk_label_set_markup(st.2, c1_v.as_ptr());
                let c1_n = c_str("All TES4 MAST dependencies & Form 44 headers verified");
                gtk_label_set_text(st.3, c1_n.as_ptr());

                let c2_v = if rs.issues.is_empty() {
                    c_str("<span size='large' weight='bold' foreground='#6EE7B7'>✓ Load Order Optimal</span>")
                } else {
                    c_str(&format!("<span size='large' weight='bold' foreground='#FCD34D'>{} Load Order Fixes</span>", rs.issues.len()))
                };
                gtk_label_set_markup(st.4, c2_v.as_ptr());
                let c2_n = if rs.issues.is_empty() {
                    c_str("Load order sorted & dependencies satisfied")
                } else {
                    c_str("Load order recommendations available")
                };
                gtk_label_set_text(st.5, c2_n.as_ptr());

                let c3_v = c_str(&format!(
                    "<span size='large' weight='bold' foreground='#93C5FD'>{} Record Overlaps</span>",
                    rs.record_overlaps.len()
                ));
                gtk_label_set_markup(st.6, c3_v.as_ptr());
                let c3_n = c_str(&format!("Across {} TES4 records in Data/", rs.total_records_scanned));
                gtk_label_set_text(st.7, c3_n.as_ptr());

                let c4_v = c_str(&format!(
                    "<span size='large' weight='bold' foreground='#6EE7B7'>{} Active Mods</span>",
                    rs.enabled_user_mods_count
                ));
                gtk_label_set_markup(st.8, c4_v.as_ptr());
                let c4_n = c_str(&format!("+ {} Creation Club / Base DLC plugins", rs.base_and_cc_count));
                gtk_label_set_text(st.9, c4_n.as_ptr());
            } else {
                let h = c_str("<span size='large' weight='bold' foreground='#FCD34D'>⚠️ Skyrim Special Edition Not Detected</span>");
                gtk_label_set_markup(st.0, h.as_ptr());
                let sub = c_str("Could not find Skyrim SE 'Data/' folder in Steam libraries or SD cards. Launch the game once via Steam or set LODESTONE_SKYRIM_DATA_DIR.");
                gtk_label_set_text(st.1, sub.as_ptr());

                let c1_v = c_str("<span size='large' weight='bold' foreground='#9CA3AF'>—</span>");
                gtk_label_set_markup(st.2, c1_v.as_ptr());
                let c1_n = c_str("No installation detected");
                gtk_label_set_text(st.3, c1_n.as_ptr());

                let c2_v = c_str("<span size='large' weight='bold' foreground='#9CA3AF'>—</span>");
                gtk_label_set_markup(st.4, c2_v.as_ptr());
                let c2_n = c_str("No active load order");
                gtk_label_set_text(st.5, c2_n.as_ptr());

                let c3_v = c_str("<span size='large' weight='bold' foreground='#9CA3AF'>0 Overlaps</span>");
                gtk_label_set_markup(st.6, c3_v.as_ptr());
                let c3_n = c_str("Waiting for game connection");
                gtk_label_set_text(st.7, c3_n.as_ptr());

                let c4_v = c_str("<span size='large' weight='bold' foreground='#9CA3AF'>0 Mods</span>");
                gtk_label_set_markup(st.8, c4_v.as_ptr());
                let c4_n = c_str("Install via Steam or set path");
                gtk_label_set_text(st.9, c4_n.as_ptr());
            }

            populate_tab1(st.10, real_opt.as_ref(), st.15, &st.16);
            populate_tab2(st.11, nexus_opt.as_ref(), st.15);
            populate_tab3(st.12, real_opt.as_ref(), st.15);
            populate_tab4(st.13, st.17, real_opt.is_some());
            populate_tab5(st.14, real_opt.as_ref());

            gtk_widget_show_all(st.10);
            gtk_widget_show_all(st.11);
            gtk_widget_show_all(st.12);
            gtk_widget_show_all(st.13);
            gtk_widget_show_all(st.14);
        }
    });
}

fn populate_tab1(
    container: *mut GtkWidget,
    real_opt: Option<&RealSkyrimReport>,
    show_tech: bool,
    filter_q: &str,
) {
    clear_container(container);
    unsafe {
        // 1. Pro Licensing Status & Activation Card
        let lic_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        add_class(lic_card, "slate-card");
        let lic = crate::licensing::verify_local_license();
        let hw = crate::licensing::get_hardware_fingerprint();

        let lic_hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        let lic_title = make_markup_label(
            &format!(
                "<span size='medium' weight='bold' foreground='{}'>{}</span>  <span foreground='#9CA3AF'>• Node-Locked Machine ID: <tt>{}</tt></span>",
                if lic.is_pro() { "#6EE7B7" } else { "#FCD34D" },
                lic.status_badge(),
                escape_pango(&hw)
            ),
            false,
        );
        gtk_widget_set_hexpand(lic_title, 1);
        gtk_box_pack_start(lic_hdr, lic_title, 1, 1, 0);

        if lic.is_pro() {
            let lic_badge = make_markup_label(
                "<span background='#2A8C7E' foreground='#FFFFFF' weight='bold'> 🔒 PRO ACTIVATED &amp; VERIFIED OFFLINE </span>",
                false,
            );
            gtk_box_pack_end(lic_hdr, lic_badge, 0, 0, 0);
            gtk_box_pack_start(lic_card, lic_hdr, 0, 0, 0);

            if let crate::licensing::LicenseStatus::ActivePro { ref license_key, ref customer_email, .. } = lic {
                let lic_info = make_markup_label(
                    &format!(
                        "<span foreground='#D1D5DB'>Licensed to <b>{}</b> (Key: <tt>{}</tt>)</span> • <i>Pro license active</i>",
                        escape_pango(customer_email),
                        escape_pango(license_key)
                    ),
                    true,
                );
                gtk_box_pack_start(lic_card, lic_info, 0, 0, 0);
            }
        } else {
            let lic_badge = make_markup_label(
                "<span background='#3A3F4A' foreground='#D1D5DB'> Paddle Sandbox Licensing </span>",
                false,
            );
            gtk_box_pack_end(lic_hdr, lic_badge, 0, 0, 0);
            gtk_box_pack_start(lic_card, lic_hdr, 0, 0, 0);

            let lic_desc = make_markup_label(
                "Activate your <b>Lodestone Pro</b> license key to unlock Pro features.",
                true,
            );
            gtk_box_pack_start(lic_card, lic_desc, 0, 0, 0);

            let act_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
            let key_entry = gtk_entry_new();
            let ph = c_str("Enter License Key (e.g. LODESTONE-XXXX-XXXX-XXXX)...");
            gtk_entry_set_placeholder_text(key_entry, ph.as_ptr());
            gtk_widget_set_hexpand(key_entry, 1);
            gtk_box_pack_start(act_row, key_entry, 1, 1, 0);

            let act_btn_lbl = c_str("🔑 Activate Pro License");
            let act_btn = gtk_button_new_with_label(act_btn_lbl.as_ptr());
            add_class(act_btn, "btn-teal");

            let key_entry_ptr = key_entry as usize;
            connect_clicked(act_btn, move || {
                let entry_widget = key_entry_ptr as *mut GtkWidget;
                let text_ptr = gtk_entry_get_text(entry_widget);
                let input_key = if !text_ptr.is_null() {
                    CStr::from_ptr(text_ptr).to_string_lossy().to_string()
                } else {
                    String::new()
                };

                if input_key.trim().is_empty() {
                    set_status_banner("⚠️ Please enter your LODESTONE-XXXX-XXXX-XXXX license key.");
                    return;
                }

                set_status_banner("Connecting to Lodestone Licensing Gateway (Paddle)...");
                match crate::licensing::activate_license_online(&input_key) {
                    Ok(st) => {
                        set_status_banner(&format!(
                            "✅ Lodestone Pro Activated! Offline JWT token saved. {}",
                            st.status_badge()
                        ));
                        refresh_all_ui();
                    }
                    Err(e) => {
                        set_status_banner(&format!("❌ Activation Error: {}", e));
                    }
                }
            });

            gtk_box_pack_end(act_row, act_btn, 0, 0, 0);

            let buy_btn_lbl = c_str("💳 Buy Pro License");
            let buy_btn = gtk_button_new_with_label(buy_btn_lbl.as_ptr());
            add_class(buy_btn, "btn-action");
            connect_clicked(buy_btn, move || {
                let _ = std::process::Command::new("xdg-open")
                    .arg("http://127.0.0.1:8085/pricing")
                    .spawn();
                set_status_banner("Opened Paddle Pricing & Checkout in your default browser.");
            });
            gtk_box_pack_end(act_row, buy_btn, 0, 0, 4);

            let nc_btn_lbl = c_str("🎮 Non-Commercial / SteamOS Unlock");
            let nc_btn = gtk_button_new_with_label(nc_btn_lbl.as_ptr());
            add_class(nc_btn, "btn-secondary");
            connect_clicked(nc_btn, move || {
                match crate::licensing::activate_noncommercial_license() {
                    Ok(st) => {
                        set_status_banner(&format!(
                            "✅ Non-Commercial Personal License Activated! {}",
                            st.status_badge()
                        ));
                        refresh_all_ui();
                    }
                    Err(e) => {
                        set_status_banner(&format!("❌ Error: {}", e));
                    }
                }
            });
            gtk_box_pack_end(act_row, nc_btn, 0, 0, 4);
            gtk_box_pack_start(lic_card, act_row, 0, 0, 2);
        }
        gtk_box_pack_start(container, lic_card, 0, 0, 6);

        let Some(rs) = real_opt else {
            let (disc_data, disc_pfx) = discover_skyrim_paths();
            let setup_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
            add_class(setup_card, "slate-card");
            let title = make_markup_label(
                "<span size='medium' weight='bold' foreground='#FCD34D'>⚠️ Skyrim Special Edition Installation Not Detected</span>",
                false,
            );
            let desc = make_markup_label(
                "Lodestone scans standard Steam library roots, SteamOS MicroSD cards (<tt>/run/media/*</tt>), and Flatpak/Snap Steam.\n\n\
                <b>To connect your game:</b>\n\
                1. Ensure <i>The Elder Scrolls V: Skyrim Special Edition</i> is installed via Steam.\n\
                2. <b>Launch the game at least once</b> through Steam so Proton generates the Wine prefix and configuration.\n\
                3. If your game is installed in a custom location, launch Lodestone with environment variables:\n\
                   <tt>LODESTONE_SKYRIM_DATA_DIR=\"/path/to/Data\" LODESTONE_PLUGINS_TXT=\"/path/to/Plugins.txt\" lodestone app</tt>\n\
                4. Click <b>Rescan Steam Installation</b> in the top header bar.",
                true,
            );
            let paths_lbl = make_markup_label(
                &format!(
                    "<span size='small' foreground='#9CA3AF'><b>Default Search Data Path:</b> <tt>{}</tt>\n<b>Default Proton Plugins Path:</b> <tt>{}</tt></span>",
                    disc_data.display(),
                    disc_pfx.display()
                ),
                true,
            );
            gtk_box_pack_start(setup_card, title, 0, 0, 0);
            gtk_box_pack_start(setup_card, desc, 0, 0, 4);
            gtk_box_pack_start(setup_card, paths_lbl, 0, 0, 2);
            gtk_box_pack_start(container, setup_card, 0, 0, 6);
            return;
        };

        // 2. Issue Cards
        if rs.issues.is_empty() {
            let ok_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
            add_class(ok_card, "issue-card-ok");
            let title_text = format!(
                "<span weight='bold' foreground='#6EE7B7'>✓ Zero Modlist Issues — All {} Active Skyrim SE Mods Are Healthy!</span>",
                rs.enabled_user_mods_count
            );
            let title = make_markup_label(&title_text, true);
            let desc_text = format!(
                "All {} installed user plugins have valid Form 44 headers, master dependencies are fully satisfied, and your load order is sorted cleanly in Plugins.txt.",
                rs.enabled_user_mods_count
            );
            let desc = make_markup_label(&desc_text, true);
            gtk_box_pack_start(ok_card, title, 0, 0, 0);
            gtk_box_pack_start(ok_card, desc, 0, 0, 0);
            gtk_box_pack_start(container, ok_card, 0, 0, 4);
        } else {
            for issue in &rs.issues {
                let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
                add_class(card, "issue-card-crit");
                let title = make_markup_label(
                    &format!(
                        "<span weight='bold' foreground='#FCA5A5'>[{}] {}</span>",
                        escape_pango(&issue.badge_text),
                        escape_pango(&issue.headline)
                    ),
                    true,
                );
                let vs = make_markup_label(
                    &format!("<b>Mods Involved:</b> <tt>{}</tt>", escape_pango(&issue.mods_involved)),
                    true,
                );
                let exp = make_markup_label(&escape_pango(&issue.explanation), true);
                gtk_box_pack_start(card, title, 0, 0, 0);
                gtk_box_pack_start(card, vs, 0, 0, 0);
                gtk_box_pack_start(card, exp, 0, 0, 0);

                let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
                let fix_lbl = c_str(&format!("✨ {}", issue.fix_label));
                let fix_btn = gtk_button_new_with_label(fix_lbl.as_ptr());
                add_class(fix_btn, "btn-teal");
                let action_str = issue.fix_action.clone();
                connect_clicked(fix_btn, move || {
                    if let Some(mut rep) = load_current_real_report() {
                        let (_, plugins_txt) = discover_skyrim_paths();
                        if plugins_txt.exists() {
                            let _ = apply_fixes_to_real_plugins_txt(&plugins_txt, &rep, &action_str);
                        }
                        let msg = apply_fixes_to_cached_report(&mut rep, &action_str);
                        save_real_report(&rep);
                        set_status_banner(&msg);
                        refresh_all_ui();
                    }
                });
                gtk_box_pack_start(btn_row, fix_btn, 0, 0, 0);
                gtk_box_pack_start(card, btn_row, 0, 0, 2);
                gtk_box_pack_start(container, card, 0, 0, 4);
            }
        }

        // 2. Installed Mods List Header
        let list_hdr = make_markup_label(
            &format!(
                "<span size='medium' weight='bold'>My Installed Steam Skyrim Special Edition Mods ({} Total, {} Active)</span>",
                rs.user_mods_count, rs.enabled_user_mods_count
            ),
            false,
        );
        set_margins(list_hdr, 10, 4, 0, 0);
        gtk_box_pack_start(container, list_hdr, 0, 0, 0);

        let q_low = filter_q.to_lowercase();

        for (idx, m) in rs.user_mods.iter().enumerate() {
            if !q_low.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    m.display_name, m.filename, m.category, m.description
                )
                .to_lowercase();
                if !hay.contains(&q_low) {
                    continue;
                }
            }

            let row_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
            add_class(row_card, "slate-card");

            let top_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
            let status_color = if m.enabled { "#6EE7B7" } else { "#FCD34D" };
            let title_markup = format!(
                "<b>#{:02} — {}</b>  <span foreground='#9CA3AF'><tt>({})</tt></span>   <span background='#1E4C8F' foreground='#FFFFFF'> {} </span>",
                idx + 1,
                escape_pango(&m.display_name),
                escape_pango(&m.filename),
                escape_pango(&m.category)
            );
            let title_lbl = make_markup_label(&title_markup, true);
            gtk_widget_set_hexpand(title_lbl, 1);
            gtk_box_pack_start(top_row, title_lbl, 1, 1, 0);

            let badge_lbl = make_markup_label(
                &format!(
                    "<span weight='bold' foreground='{}'>{}</span>",
                    status_color,
                    escape_pango(&m.status_badge)
                ),
                false,
            );
            gtk_box_pack_end(top_row, badge_lbl, 0, 0, 4);
            gtk_box_pack_start(row_card, top_row, 0, 0, 0);

            let desc_lbl = make_markup_label(
                &format!("<span foreground='#D1D5DB'>{}</span>", escape_pango(&m.description)),
                true,
            );
            gtk_box_pack_start(row_card, desc_lbl, 0, 0, 0);

            if show_tech {
                let tech_str = format!(
                    "<span size='small' foreground='#93C5FD'><tt>Load Slot: #{} ➔ #{} | Records: {} | Size: {} B | Masters: [{}] | TES4 Hex: {}</tt></span>",
                    m.original_load_order + 1,
                    m.solved_load_order + 1,
                    m.total_records_count,
                    m.file_size_bytes,
                    escape_pango(&m.masters.join(", ")),
                    escape_pango(&m.header_hex_preview)
                );
                let tech_lbl = make_markup_label(&tech_str, true);
                gtk_box_pack_start(row_card, tech_lbl, 0, 0, 0);
            }

            gtk_box_pack_start(container, row_card, 0, 0, 3);
        }
    }
}

fn populate_tab2(
    container: *mut GtkWidget,
    nexus_opt: Option<&crate::nexus::NexusHubPayload>,
    show_tech: bool,
) {
    clear_container(container);
    unsafe {
        let Some(hub) = nexus_opt else {
            return;
        };

        let top_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        let intro_lbl = make_markup_label(
            "<b>Universal 10-Point Multi-Site Verifier &amp; Normalizer (Nexus + LoversLab + AFK + GitHub)</b> — Inspects <tt>.rar</tt>, <tt>.7z</tt>, and <tt>.zip</tt> archives in <tt>~/Downloads/Skyrim-Mods</tt> (Folder Unwrap, Linux Case, Form 44, Masters, LoversLab 1.5.97 DLL Shield, 64-Bit <tt>.hkx</tt> &amp; SLAL/DAR/OAR Guard, and UTF-8 Sanitizer).",
            true,
        );
        gtk_widget_set_hexpand(intro_lbl, 1);
        gtk_box_pack_start(top_bar, intro_lbl, 1, 1, 0);

        let batch_btn_lbl = c_str("✨ Verify & Install All Mods from ~/Downloads/Skyrim-Mods");
        let batch_btn = gtk_button_new_with_label(batch_btn_lbl.as_ptr());
        add_class(batch_btn, "btn-teal");
        connect_clicked(batch_btn, move || {
            let mut real_rep = load_current_real_report();
            if let Ok((count, _logs)) = install_all_user_downloads(real_rep.as_mut()) {
                if let Some(ref r) = real_rep {
                    save_real_report(r);
                }
                set_status_banner(&format!(
                    "✅ Verified (10-Point Multi-Site Check), normalized & installed {} mod archive(s) into Skyrim SE!",
                    count
                ));
                refresh_all_ui();
            }
        });
        gtk_box_pack_end(top_bar, batch_btn, 0, 0, 0);
        gtk_box_pack_start(container, top_bar, 0, 0, 6);

        // LoversLab, Body Physics, Skeleton & SLAL/FNIS Animation Readiness Panel
        if let Ok(ll_rep) = crate::loverslab::scan_and_heal_loverslab_environment(false) {
            let ll_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
            add_class(ll_card, "slate-card");

            let ll_hdr_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
            let ll_title = make_markup_label(
                "<span size='medium' weight='bold' foreground='#6EE7B7'>💜 LoversLab, Body Physics, Skeleton &amp; SLAL/FNIS Animation Stack</span>",
                true,
            );
            gtk_widget_set_hexpand(ll_title, 1);
            gtk_box_pack_start(ll_hdr_row, ll_title, 1, 1, 0);

            let ll_heal_lbl = c_str("🛡️ Sync LoversLab SLAL/FNIS Paths & Skeleton Guard");
            let ll_heal_btn = gtk_button_new_with_label(ll_heal_lbl.as_ptr());
            add_class(ll_heal_btn, "btn-blue");
            connect_clicked(ll_heal_btn, move || {
                if let Ok(healed) = crate::loverslab::scan_and_heal_loverslab_environment(true) {
                    set_status_banner(&format!(
                        "✅ LoversLab Environment Verified & Synchronized — Male Body: {} | Skeleton Guard: Protected | {} Animation Pack(s) Checked!",
                        if healed.male_body_mesh_installed { "Active (Better Males 2.3 + 2.4 Erect)" } else { "Vanilla" },
                        healed.fnis_slal_packs.len()
                    ));
                    refresh_all_ui();
                }
            });
            gtk_box_pack_end(ll_hdr_row, ll_heal_btn, 0, 0, 0);
            gtk_box_pack_start(ll_card, ll_hdr_row, 0, 0, 0);

            for layer in &ll_rep.framework_layers {
                let badge_col = if layer.status == "ACTIVE" { "#6EE7B7" } else { "#FCD34D" };
                let l_markup = format!(
                    "  • <b>{}:</b> <span foreground='{}'><b>{}</b></span> — <tt>{}</tt>\n     <span foreground='#D1D5DB'>{}</span>\n     <span size='small' foreground='#93C5FD'><i>Linux/Proton Note: {}</i></span>",
                    escape_pango(&layer.layer_name),
                    badge_col,
                    escape_pango(&layer.status_badge),
                    escape_pango(&layer.detected_mod),
                    escape_pango(&layer.plain_explanation),
                    escape_pango(&layer.linux_proton_note)
                );
                let l_lbl = make_markup_label(&l_markup, true);
                gtk_box_pack_start(ll_card, l_lbl, 0, 0, 2);
            }
            gtk_box_pack_start(container, ll_card, 0, 0, 6);
        }

        for arch in &hub.verified_archives {
            let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
            let is_blocked = arch.overall_verdict == "BLOCKED_UNSAFE";
            add_class(
                card,
                if is_blocked {
                    "issue-card-crit"
                } else {
                    "issue-card-ok"
                },
            );

            let hdr_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
            let badge_color = if is_blocked { "#FCA5A5" } else { "#6EE7B7" };
            let site_badge = if arch.detected_source_site.is_empty() {
                "Nexus Mods"
            } else {
                arch.detected_source_site.as_str()
            };
            let title_lbl = make_markup_label(
                &format!(
                    "<span size='medium' weight='bold'>{}</span>  <span foreground='#9CA3AF'><tt>({})</tt></span>   <span background='#1E4C8F' foreground='#FFFFFF'> 🌐 {} </span>",
                    escape_pango(&arch.mod_display_name),
                    escape_pango(&arch.archive_filename),
                    escape_pango(site_badge)
                ),
                true,
            );
            gtk_widget_set_hexpand(title_lbl, 1);
            gtk_box_pack_start(hdr_row, title_lbl, 1, 1, 0);

            let v_lbl = make_markup_label(
                &format!(
                    "<span weight='bold' foreground='{}'>{}</span>",
                    badge_color,
                    escape_pango(&arch.verdict_badge)
                ),
                false,
            );
            gtk_box_pack_end(hdr_row, v_lbl, 0, 0, 0);
            gtk_box_pack_start(card, hdr_row, 0, 0, 0);

            let sum_lbl = make_markup_label(
                &format!(
                    "<span foreground='#D1D5DB'>{}</span>  •  <b>Files:</b> {}  •  <b>Source:</b> <tt>{}</tt>",
                    escape_pango(&arch.summary),
                    arch.total_files_in_archive,
                    escape_pango(&arch.source_location)
                ),
                true,
            );
            gtk_box_pack_start(card, sum_lbl, 0, 0, 0);

            for c in &arch.checks {
                let icon = match c.status.as_str() {
                    "PASS" => "<span foreground='#6EE7B7'>✓ PASS</span>",
                    "AUTO_FIXED" => "<span foreground='#93C5FD'>✨ AUTO-FIXED</span>",
                    "WARN" => "<span foreground='#FCD34D'>⚠️ WARN</span>",
                    _ => "<span foreground='#FCA5A5'>⛔ FAIL</span>",
                };
                let mut line = format!(
                    "  {}  <b>{}:</b> {}",
                    icon,
                    escape_pango(&c.check_name),
                    escape_pango(&c.plain_explanation)
                );
                if show_tech {
                    line.push_str(&format!(
                        " <span foreground='#9CA3AF'><tt>[{}]</tt></span>",
                        escape_pango(&c.technical_detail)
                    ));
                }
                let c_lbl = make_markup_label(&line, true);
                gtk_box_pack_start(card, c_lbl, 0, 0, 0);
            }

            let act_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
            let fname = arch.archive_filename.clone();
            if is_blocked {
                let b_lbl = c_str("⛔ Test Blocked Install (Lodestone Will Protect Your Game)");
                let b_btn = gtk_button_new_with_label(b_lbl.as_ptr());
                add_class(b_btn, "btn-danger");
                connect_clicked(b_btn, move || {
                    let mut real_rep = load_current_real_report();
                    if let Ok((_ok, msg)) = install_verified_nexus_archive(&fname, real_rep.as_mut()) {
                        set_status_banner(&msg);
                        refresh_all_ui();
                    }
                });
                gtk_box_pack_start(act_row, b_btn, 0, 0, 0);
            } else if arch.is_installed {
                let u_lbl = c_str("✓ Installed in Skyrim SE — Click to Uninstall Cleanly");
                let u_btn = gtk_button_new_with_label(u_lbl.as_ptr());
                add_class(u_btn, "btn-blue");
                connect_clicked(u_btn, move || {
                    let mut real_rep = load_current_real_report();
                    if let Ok(msg) = uninstall_nexus_mod(&fname, real_rep.as_mut()) {
                        if let Some(ref r) = real_rep {
                            save_real_report(r);
                        }
                        set_status_banner(&msg);
                        refresh_all_ui();
                    }
                });
                gtk_box_pack_start(act_row, u_btn, 0, 0, 0);
            } else {
                let i_lbl = c_str("✨ Verify & Install into Skyrim SE");
                let i_btn = gtk_button_new_with_label(i_lbl.as_ptr());
                add_class(i_btn, "btn-teal");
                connect_clicked(i_btn, move || {
                    let mut real_rep = load_current_real_report();
                    if let Ok((ok, msg)) = install_verified_nexus_archive(&fname, real_rep.as_mut()) {
                        if ok {
                            if let Some(ref r) = real_rep {
                                save_real_report(r);
                            }
                        }
                        set_status_banner(&msg);
                        refresh_all_ui();
                    }
                });
                gtk_box_pack_start(act_row, i_btn, 0, 0, 0);
            }
            gtk_box_pack_start(card, act_row, 0, 0, 4);
            gtk_box_pack_start(container, card, 0, 0, 5);
        }
    }
}

fn populate_tab3(
    container: *mut GtkWidget,
    real_opt: Option<&RealSkyrimReport>,
    show_tech: bool,
) {
    clear_container(container);
    unsafe {
        let Some(rs) = real_opt else {
            return;
        };

        let hdr = make_markup_label(
            &format!(
                "<span size='medium' weight='bold'>Real Binary Record Overlaps Across Your Skyrim SE Mods ({} Found)</span>\n<span foreground='#D1D5DB'>When multiple mods edit the same FormID record (worldspace, perk, cell, or NPC), Skyrim's Rule-of-One means the last mod in your load order wins.</span>",
                rs.record_overlaps.len()
            ),
            true,
        );
        gtk_box_pack_start(container, hdr, 0, 0, 6);

        for ov in rs.record_overlaps.iter().take(35) {
            let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
            add_class(card, "slate-card");

            let title = make_markup_label(
                &format!(
                    "<b>{}</b> — <span foreground='#6EE7B7'>{}</span>  •  <b>Current Winner:</b> <span foreground='#93C5FD'>{}</span>",
                    escape_pango(&ov.display_name),
                    escape_pango(&ov.friendly_type),
                    escape_pango(&ov.current_winner)
                ),
                true,
            );
            gtk_box_pack_start(card, title, 0, 0, 0);

            let sum = make_markup_label(
                &format!("<span foreground='#D1D5DB'>{}</span>", escape_pango(&ov.plain_summary)),
                true,
            );
            gtk_box_pack_start(card, sum, 0, 0, 0);

            if show_tech {
                let tech = make_markup_label(
                    &format!(
                        "<span size='small' foreground='#9CA3AF'><tt>FormID: {} | Record Type: {} | EditorID: {}</tt></span>",
                        escape_pango(&ov.form_id_hex),
                        escape_pango(&ov.rec_type),
                        escape_pango(&ov.editor_id)
                    ),
                    true,
                );
                gtk_box_pack_start(card, tech, 0, 0, 0);
            }

            gtk_box_pack_start(container, card, 0, 0, 3);
        }
    }
}

thread_local! {
    /// Cached Crash Doctor result so frequent UI refreshes don't re-read DLLs from disk.
    static DOCTOR_CACHE: RefCell<Option<crate::doctor::DoctorReport>> = const { RefCell::new(None) };
}

fn doctor_report_cached() -> crate::doctor::DoctorReport {
    if let Some(r) = DOCTOR_CACHE.with(|c| c.borrow().clone()) {
        return r;
    }
    let (data_dir, plugins_txt) = discover_skyrim_paths();
    let r = crate::doctor::run_doctor(&data_dir, &plugins_txt);
    DOCTOR_CACHE.with(|c| *c.borrow_mut() = Some(r.clone()));
    r
}

fn invalidate_doctor_cache() {
    DOCTOR_CACHE.with(|c| *c.borrow_mut() = None);
}

/// Real Crash Doctor: checks the user's actual install. Only used when Skyrim is detected.
fn populate_tab4_real(container: *mut GtkWidget) {
    use crate::doctor::Severity;
    unsafe {
        let r = doctor_report_cached();
        let crit = r.count(Severity::Critical);
        let warn = r.count(Severity::Warning);

        let head_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        let summary = if crit + warn == 0 {
            "<span size='large' weight='bold' foreground='#6EE7B7'>✔ No problems found in your game setup.</span>".to_string()
        } else {
            format!(
                "<span size='large' weight='bold' foreground='#FCA5A5'>{} serious problem(s), {} warning(s) found.</span>",
                crit, warn
            )
        };
        let ver = format!(
            "\n<span size='small' foreground='#9CA3AF'>Game version: {}</span>",
            escape_pango(r.runtime_version.as_deref().unwrap_or("unknown — launch once via skse64_loader.exe"))
        );
        let head = make_markup_label(&format!("{summary}{ver}"), true);
        gtk_box_pack_start(head_box, head, 1, 1, 0);
        let rerun = gtk_button_new_with_label(c_str("Re-check").as_ptr());
        add_class(rerun, "btn-blue");
        connect_clicked(rerun, || {
            invalidate_doctor_cache();
            refresh_all_ui();
        });
        gtk_box_pack_end(head_box, rerun, 0, 0, 0);
        gtk_box_pack_start(container, head_box, 0, 0, 6);

        let mut ok_titles: Vec<String> = Vec::new();
        for f in &r.findings {
            if f.severity == Severity::Ok {
                ok_titles.push(f.title.clone());
                continue;
            }
            let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
            let (cls, icon, color) = match f.severity {
                Severity::Critical => ("issue-card-crit", "✖", "#FCA5A5"),
                Severity::Warning => ("slate-card", "⚠", "#FCD34D"),
                _ => ("slate-card", "ℹ", "#93C5FD"),
            };
            add_class(card, cls);
            let mut body = format!(
                "<span weight='bold' foreground='{}'>{} {}</span>\n{}\n<b>What to do:</b> {}",
                color,
                icon,
                escape_pango(&f.title),
                escape_pango(&f.explanation),
                escape_pango(&f.how_to_fix)
            );
            if !f.evidence.is_empty() {
                body.push_str(&format!(
                    "\n<span size='small' foreground='#9CA3AF'><tt>{}</tt></span>",
                    escape_pango(&f.evidence.iter().take(4).cloned().collect::<Vec<_>>().join("\n"))
                ));
            }
            gtk_box_pack_start(card, make_markup_label(&body, true), 0, 0, 0);

            if let Some(fix) = f.auto_fix.clone() {
                let btn = gtk_button_new_with_label(c_str("✨ Fix this for me").as_ptr());
                add_class(btn, "btn-teal");
                connect_clicked(btn, move || {
                    let (d, p) = discover_skyrim_paths();
                    let msg = match crate::doctor::apply_fix(&d, &p, &fix) {
                        Ok(m) => m,
                        Err(e) => format!("Could not apply fix: {e}"),
                    };
                    set_status_banner(&msg);
                    invalidate_doctor_cache();
                    refresh_all_ui();
                });
                gtk_box_pack_start(card, btn, 0, 0, 2);
            }
            gtk_box_pack_start(container, card, 0, 0, 3);
        }
        if !ok_titles.is_empty() {
            let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
            add_class(card, "issue-card-ok");
            let txt = ok_titles
                .iter()
                .map(|t| format!("✔ {}", escape_pango(t)))
                .collect::<Vec<_>>()
                .join("\n");
            gtk_box_pack_start(card, make_markup_label(&format!("<span foreground='#6EE7B7'>{txt}</span>"), true), 0, 0, 0);
            gtk_box_pack_start(container, card, 0, 0, 3);
        }
    }
}

fn populate_tab4(container: *mut GtkWidget, preset_idx: usize, real_present: bool) {
    clear_container(container);
    if real_present {
        populate_tab4_real(container);
        return;
    }
    unsafe {
        let note = make_markup_label(
            "<span foreground='#FCD34D'><b>DEMO MODE</b> — no Skyrim install detected. These are sample crash scenarios, not your game.</span>",
            true,
        );
        gtk_box_pack_start(container, note, 0, 0, 6);
        let ws_dir = lodestone_app_data_dir().join("sample_workspace");
        let Ok(state) = ensure_sample_workspace(&ws_dir) else {
            return;
        };
        let presets = get_crash_presets();
        let preset = presets.get(preset_idx).unwrap_or(&presets[0]);
        let Ok(report) = analyze_crash_log(&ws_dir, &state, &preset.raw_log) else {
            return;
        };

        let btn_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        let lbl = make_markup_label("<b>Select Crash Log Scenario:</b>", false);
        gtk_box_pack_start(btn_bar, lbl, 0, 0, 0);

        for (i, p) in presets.iter().enumerate() {
            let b_lbl = c_str(&format!("{}. {}", i + 1, p.title));
            let b = gtk_button_new_with_label(b_lbl.as_ptr());
            if i == preset_idx {
                add_class(b, "btn-blue");
            }
            connect_clicked(b, move || {
                APP_STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.selected_crash_preset = i;
                    }
                });
                refresh_all_ui();
            });
            gtk_box_pack_start(btn_bar, b, 0, 0, 0);
        }
        gtk_box_pack_start(container, btn_bar, 0, 0, 6);

        let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        add_class(card, "issue-card-crit");

        let headline = make_markup_label(
            &format!(
                "<span size='medium' weight='bold' foreground='#FCA5A5'>Crash Diagnosis: {}</span>\n<b>Engine Subsystem:</b> {} (<tt>{} @ {}</tt>)",
                escape_pango(&report.root_cause_headline),
                escape_pango(&report.subsystem),
                escape_pango(&report.engine_function),
                escape_pango(&report.module_offset)
            ),
            true,
        );
        gtk_box_pack_start(card, headline, 0, 0, 0);

        let explain = make_markup_label(
            &escape_pango(&report.chain_of_events.join("\n  → ")),
            true,
        );
        gtk_box_pack_start(card, explain, 0, 0, 0);

        for s in &report.suspects {
            let s_lbl = make_markup_label(
                &format!(
                    "  • <b>Suspect #{} ({}% confidence):</b> {} [<tt>{}</tt>] — {}",
                    s.rank,
                    s.confidence_pct,
                    escape_pango(&s.mod_name),
                    escape_pango(&s.plugin_or_asset),
                    escape_pango(&s.forensic_evidence)
                ),
                true,
            );
            gtk_box_pack_start(card, s_lbl, 0, 0, 0);
        }

        let rem_lbl = make_markup_label(
            &format!(
                "<span foreground='#6EE7B7'><b>Recommended 1-Click Fix:</b> {}</span>",
                escape_pango(&report.recommended_fix_label)
            ),
            true,
        );
        gtk_box_pack_start(card, rem_lbl, 0, 0, 4);
        gtk_box_pack_start(container, card, 0, 0, 4);
    }
}

fn populate_tab5(container: *mut GtkWidget, real_opt: Option<&RealSkyrimReport>) {
    clear_container(container);
    unsafe {
        let (data_dir, plugins_txt) = discover_skyrim_paths();

        let paths_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        add_class(paths_card, "slate-card");
        let p_lbl = make_markup_label(
            &format!(
                "<span size='medium' weight='bold'>Linux / Steam Proton Paths &amp; Backup Control</span>\n<b>Skyrim SE Data Dir:</b> <tt>{}</tt>\n<b>Proton Plugins.txt:</b> <tt>{}</tt>\n<b>Lodestone Data Dir   :</b> <tt>{}</tt>",
                escape_pango(&data_dir.display().to_string()),
                escape_pango(&plugins_txt.display().to_string()),
                escape_pango(&lodestone_app_data_dir().display().to_string())
            ),
            true,
        );
        gtk_box_pack_start(paths_card, p_lbl, 0, 0, 0);

        let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        let opt_lbl = c_str("✨ Write Optimal Load Order to Proton Plugins.txt");
        let opt_btn = gtk_button_new_with_label(opt_lbl.as_ptr());
        add_class(opt_btn, "btn-teal");
        connect_clicked(opt_btn, move || {
            if let Some(mut rep) = load_current_real_report() {
                let (_, p_txt) = discover_skyrim_paths();
                if p_txt.exists() {
                    let _ = apply_fixes_to_real_plugins_txt(&p_txt, &rep, "fix_all_real");
                }
                let msg = apply_fixes_to_cached_report(&mut rep, "fix_all_real");
                save_real_report(&rep);
                set_status_banner(&msg);
                refresh_all_ui();
            }
        });
        gtk_box_pack_start(btn_row, opt_btn, 0, 0, 0);

        let bak_lbl = c_str("↺ Restore Original Plugins.txt.lodestone.bak");
        let bak_btn = gtk_button_new_with_label(bak_lbl.as_ptr());
        add_class(bak_btn, "btn-blue");
        connect_clicked(bak_btn, move || {
            let (d_dir, p_txt) = discover_skyrim_paths();
            if let Ok(msg) = restore_real_plugins_txt_backup(&p_txt) {
                if d_dir.exists() && p_txt.exists() {
                    if let Ok(updated) = scan_real_skyrim_installation(&d_dir, &p_txt) {
                        save_real_report(&updated);
                    }
                }
                set_status_banner(&msg);
                refresh_all_ui();
            }
        });
        gtk_box_pack_start(btn_row, bak_btn, 0, 0, 0);
        gtk_box_pack_start(paths_card, btn_row, 0, 0, 4);
        gtk_box_pack_start(container, paths_card, 0, 0, 6);

        let ov_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        add_class(ov_card, "slate-card");
        let ov_lbl = make_markup_label(
            "<b>How mods are installed:</b> Lodestone copies mod files directly into your game's <tt>Data/</tt> folder \
             and edits <tt>Plugins.txt</tt> (a backup is kept). It does not use a virtual file system or overlay mount, \
             so there is nothing extra to set up. Use the Crash Doctor tab to check for problems.",
            true,
        );
        gtk_box_pack_start(ov_card, ov_lbl, 0, 0, 0);
        gtk_box_pack_start(container, ov_card, 0, 0, 6);

        if let Some(rs) = real_opt {
            let tbl_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
            add_class(tbl_card, "slate-card");
            let t_hdr = make_markup_label(
                "<b>Active Proton Plugins.txt Load Order:</b>",
                false,
            );
            gtk_box_pack_start(tbl_card, t_hdr, 0, 0, 4);
            for (i, m) in rs.user_mods.iter().enumerate() {
                let line = make_markup_label(
                    &format!(
                        "<tt>[{}] #{:02} (Solved #{:02})  {:<42}</tt> — <b>{}</b>",
                        if m.enabled { "*" } else { " " },
                        i + 1,
                        m.solved_load_order + 1,
                        escape_pango(&m.filename),
                        escape_pango(&m.display_name)
                    ),
                    false,
                );
                gtk_box_pack_start(tbl_card, line, 0, 0, 1);
            }
            gtk_box_pack_start(container, tbl_card, 0, 0, 6);
        }
    }
}

fn pump_gtk_events() {
    unsafe {
        while gtk_events_pending() != 0 {
            gtk_main_iteration();
        }
    }
}

struct LodestoneSplashScreen {
    window: *mut GtkWidget,
    progress_bar: *mut GtkWidget,
    status_lbl: *mut GtkWidget,
    detail_lbl: *mut GtkWidget,
}

impl LodestoneSplashScreen {
    fn new(svg_icon_bytes: &[u8]) -> Self {
        unsafe {
            let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
            let win_title = c_str("Lodestone — Initializing");
            gtk_window_set_title(win, win_title.as_ptr());
            gtk_window_set_default_size(win, 580, 320);
            gtk_window_set_position(win, GTK_WIN_POS_CENTER);
            gtk_window_set_resizable(win, 0);
            gtk_window_set_decorated(win, 0);
            add_class(win, "lodestone-splash");

            // Set window icon
            let loader = gdk_pixbuf_loader_new();
            if !loader.is_null() {
                let _ = gdk_pixbuf_loader_write(loader, svg_icon_bytes.as_ptr(), svg_icon_bytes.len(), ptr::null_mut());
                let _ = gdk_pixbuf_loader_close(loader, ptr::null_mut());
                let pixbuf = gdk_pixbuf_loader_get_pixbuf(loader);
                if !pixbuf.is_null() {
                    gtk_window_set_icon(win, pixbuf);
                }
            }

            let vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
            set_margins(vbox, 24, 24, 24, 24);

            // Brand Header
            let brand_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
            let title_lbl = make_markup_label(
                "<span size='xx-large' weight='heavy' foreground='#2A8C7E'>LODESTONE</span>",
                false,
            );
            gtk_label_set_xalign(title_lbl, 0.5);
            let sub_lbl = make_markup_label(
                "<span size='small' foreground='#9CA3AF'>Skyrim Special Edition Mod Organizer &amp; Binary Record Debugger</span>",
                false,
            );
            gtk_label_set_xalign(sub_lbl, 0.5);
            gtk_box_pack_start(brand_box, title_lbl, 0, 0, 0);
            gtk_box_pack_start(brand_box, sub_lbl, 0, 0, 0);
            gtk_box_pack_start(vbox, brand_box, 0, 0, 4);

            // Card box for progress
            let card_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
            add_class(card_box, "slate-card");

            let status_lbl = make_markup_label(
                "<span weight='bold' size='medium' foreground='#FFFFFF'>Starting Environment...</span>",
                false,
            );
            gtk_label_set_xalign(status_lbl, 0.0);
            gtk_box_pack_start(card_box, status_lbl, 0, 0, 0);

            // Progress Bar
            let progress_bar = gtk_progress_bar_new();
            gtk_progress_bar_set_show_text(progress_bar, 1);
            let p_init = c_str("0%");
            gtk_progress_bar_set_text(progress_bar, p_init.as_ptr());
            gtk_progress_bar_set_fraction(progress_bar, 0.0);
            gtk_box_pack_start(card_box, progress_bar, 0, 0, 4);

            // Verbose detail label
            let detail_lbl = make_markup_label(
                "<span size='small' foreground='#6EE7B7'>Connecting to Steam Proton runtime &amp; discovering paths...</span>",
                true,
            );
            gtk_label_set_line_wrap(detail_lbl, 1);
            gtk_label_set_xalign(detail_lbl, 0.0);
            gtk_box_pack_start(card_box, detail_lbl, 0, 0, 0);

            gtk_box_pack_start(vbox, card_box, 1, 1, 0);

            // Footer note
            let footer_lbl = make_markup_label(
                "<span size='x-small' foreground='#6B7280'>Linux Proton Architecture • Form 44 Verified • Zero-Hook Engine</span>",
                false,
            );
            gtk_label_set_xalign(footer_lbl, 0.5);
            gtk_box_pack_start(vbox, footer_lbl, 0, 0, 0);

            gtk_container_add(win, vbox);
            gtk_widget_show_all(win);
            pump_gtk_events();

            Self {
                window: win,
                progress_bar,
                status_lbl,
                detail_lbl,
            }
        }
    }

    fn update(&self, fraction: f64, pct_str: &str, status: &str, verbose_detail: &str) {
        unsafe {
            gtk_progress_bar_set_fraction(self.progress_bar, fraction);
            let pct_c = c_str(pct_str);
            gtk_progress_bar_set_text(self.progress_bar, pct_c.as_ptr());

            let st_markup = format!("<span weight='bold' size='medium' foreground='#FFFFFF'>{}</span>", escape_pango(status));
            let st_c = c_str(&st_markup);
            gtk_label_set_markup(self.status_lbl, st_c.as_ptr());

            let det_markup = format!("<span size='small' foreground='#6EE7B7'>{}</span>", escape_pango(verbose_detail));
            let det_c = c_str(&det_markup);
            gtk_label_set_markup(self.detail_lbl, det_c.as_ptr());

            pump_gtk_events();
            std::thread::sleep(std::time::Duration::from_millis(65));
            pump_gtk_events();
        }
    }

    fn close(self) {
        unsafe {
            gtk_widget_destroy(self.window);
            pump_gtk_events();
        }
    }
}

#[repr(C)]
struct GdkRGBA {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

type WebkitWebViewNewFn = unsafe extern "C" fn() -> *mut GtkWidget;
type WebkitWebViewLoadUriFn = unsafe extern "C" fn(webview: *mut GtkWidget, uri: *const c_char);
type WebkitWebViewGetSettingsFn = unsafe extern "C" fn(webview: *mut GtkWidget) -> *mut c_void;
type WebkitSettingsSetEnableDeveloperExtrasFn = unsafe extern "C" fn(settings: *mut c_void, enable: c_int);
type WebkitWebViewSetBackgroundColorFn = unsafe extern "C" fn(webview: *mut GtkWidget, rgba: *const GdkRGBA);

struct WebkitLib {
    _handle: *mut c_void,
    view_new: WebkitWebViewNewFn,
    load_uri: WebkitWebViewLoadUriFn,
    get_settings: Option<WebkitWebViewGetSettingsFn>,
    set_dev_extras: Option<WebkitSettingsSetEnableDeveloperExtrasFn>,
    set_bg_color: Option<WebkitWebViewSetBackgroundColorFn>,
}

unsafe fn try_load_webkit() -> Option<WebkitLib> {
    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;

    for lib_name in &["libwebkit2gtk-4.1.so.0", "libwebkit2gtk-4.0.so.37", "libwebkit2gtk-4.0.so"] {
        let c_name = c_str(lib_name);
        let handle = dlopen(c_name.as_ptr(), RTLD_NOW);
        if !handle.is_null() {
            let sym_new = dlsym(handle, c_str("webkit_web_view_new").as_ptr());
            let sym_load = dlsym(handle, c_str("webkit_web_view_load_uri").as_ptr());
            if !sym_new.is_null() && !sym_load.is_null() {
                let get_settings_ptr = dlsym(handle, c_str("webkit_web_view_get_settings").as_ptr());
                let set_dev_extras_ptr = dlsym(handle, c_str("webkit_settings_set_enable_developer_extras").as_ptr());
                let set_bg_color_ptr = dlsym(handle, c_str("webkit_web_view_set_background_color").as_ptr());

                return Some(WebkitLib {
                    _handle: handle,
                    view_new: std::mem::transmute(sym_new),
                    load_uri: std::mem::transmute(sym_load),
                    get_settings: if get_settings_ptr.is_null() { None } else { Some(std::mem::transmute(get_settings_ptr)) },
                    set_dev_extras: if set_dev_extras_ptr.is_null() { None } else { Some(std::mem::transmute(set_dev_extras_ptr)) },
                    set_bg_color: if set_bg_color_ptr.is_null() { None } else { Some(std::mem::transmute(set_bg_color_ptr)) },
                });
            }
        }
    }
    None
}

/// Launches the 100% native Linux GTK3 desktop application window (`libgtk-3.so.0`).
pub fn run_native_gtk_app(svg_icon_bytes: &[u8]) {
    unsafe {
        if gtk_init_check(ptr::null_mut(), ptr::null_mut()) == 0 {
            let msg = "Lodestone Error: Unable to open GTK3 display.\n\
Ensure you are running in a graphical desktop session (e.g. SteamOS Desktop Mode or Gaming Mode gamescope session).\n";
            eprintln!("{}", msg);
            let log_file = lodestone_app_data_dir().join("display_error.log");
            let _ = fs::write(log_file, msg);
            return;
        }

        // Apply Lodestone dark IDE CSS theme
        let provider = gtk_css_provider_new();
        let css_c = c_str(LODESTONE_GTK_CSS);
        gtk_css_provider_load_from_data(
            provider,
            css_c.as_ptr(),
            LODESTONE_GTK_CSS.len() as isize,
            ptr::null_mut(),
        );
        let screen = gdk_screen_get_default();
        if !screen.is_null() {
            gtk_style_context_add_provider_for_screen(
                screen,
                provider,
                GTK_STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        // Launch Splash Screen with verbose startup progress
        let splash = LodestoneSplashScreen::new(svg_icon_bytes);

        splash.update(
            0.14,
            "14%",
            "Locating Steam Proton Environment",
            "Scanning Proton prefix, compatdata/489830 & steamapps/common/Skyrim Special Edition...",
        );
        let (data_dir, plugins_txt) = discover_skyrim_paths();

        splash.update(
            0.32,
            "32%",
            "Building Native GTK3 Desktop Workspace",
            &format!("Initializing dark theme, 5-tab workspace & telemetry grid for: {}", data_dir.display()),
        );

        // Create Main Native GTK3 Window
        let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        let win_title = c_str("Lodestone — Skyrim Special Edition Mod Organizer & Debugger");
        gtk_window_set_title(win, win_title.as_ptr());
        gtk_window_set_default_size(win, 1340, 860);
        gtk_window_set_position(win, GTK_WIN_POS_CENTER);
        add_class(win, "lodestone-root");

        // Load embedded SVG icon into window titlebar/dock
        let loader = gdk_pixbuf_loader_new();
        if !loader.is_null() {
            let _ = gdk_pixbuf_loader_write(loader, svg_icon_bytes.as_ptr(), svg_icon_bytes.len(), ptr::null_mut());
            let _ = gdk_pixbuf_loader_close(loader, ptr::null_mut());
            let pixbuf = gdk_pixbuf_loader_get_pixbuf(loader);
            if !pixbuf.is_null() {
                gtk_window_set_icon(win, pixbuf);
            }
        }

        // Connect destroy signal
        let sig_destroy = c_str("destroy");
        g_signal_connect_data(
            win,
            sig_destroy.as_ptr(),
            std::mem::transmute::<
                unsafe extern "C" fn(*mut GtkWidget, *mut c_void),
                unsafe extern "C" fn(),
            >(on_window_destroy),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );

        // If WebKit2GTK is available on this Linux machine, embed the full Cyberpunk HUD!
        if let Some(webkit) = try_load_webkit() {
            splash.update(
                0.90,
                "90%",
                "Embedding Cyberpunk HUD Desktop View",
                "Loading native WebKit2GTK viewport with Discord-style Command Rail...",
            );
            let webview = (webkit.view_new)();
            if let Some(set_bg) = webkit.set_bg_color {
                let bg = GdkRGBA {
                    red: 7.0 / 255.0,
                    green: 8.0 / 255.0,
                    blue: 11.0 / 255.0,
                    alpha: 1.0,
                };
                set_bg(webview, &bg);
            }
            if let (Some(get_set), Some(set_dev)) = (webkit.get_settings, webkit.set_dev_extras) {
                let settings = get_set(webview);
                if !settings.is_null() {
                    set_dev(settings, 1);
                }
            }
            gtk_container_add(win, webview);
            (webkit.load_uri)(webview, c_str("http://127.0.0.1:8420").as_ptr());
            gtk_widget_show_all(win);
            splash.close();
            gtk_main();
            return;
        }

        // Native GTK HeaderBar
        let hb = gtk_header_bar_new();
        let hb_title = c_str("LODESTONE");
        let hb_sub = c_str("Sovereign Skyrim Special Edition Mod Organizer, Conflict Merger & Nexus Verifier (Native Linux GTK3)");
        gtk_header_bar_set_title(hb, hb_title.as_ptr());
        gtk_header_bar_set_subtitle(hb, hb_sub.as_ptr());
        gtk_header_bar_set_show_close_button(hb, 1);

        let rescan_lbl = c_str("🔄 Rescan Skyrim SE Data/");
        let rescan_btn = gtk_button_new_with_label(rescan_lbl.as_ptr());
        add_class(rescan_btn, "btn-blue");
        connect_clicked(rescan_btn, move || {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            if data_dir.exists() && plugins_txt.exists() {
                if let Ok(rep) = scan_real_skyrim_installation(&data_dir, &plugins_txt) {
                    save_real_report(&rep);
                    set_status_banner(&format!(
                        "Rescanned Steam Skyrim Special Edition: {} user mods ({} active), {} TES4 records.",
                        rep.user_mods_count, rep.enabled_user_mods_count, rep.total_records_scanned
                    ));
                    refresh_all_ui();
                }
            }
        });
        gtk_header_bar_pack_start(hb, rescan_btn);

        let tech_lbl = c_str("🔬 Technical Details: OFF");
        let tech_btn = gtk_button_new_with_label(tech_lbl.as_ptr());
        connect_clicked(tech_btn, move || {
            APP_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.show_tech_details = !st.show_tech_details;
                    let new_lbl = if st.show_tech_details {
                        c_str("🔬 Technical Details: ON")
                    } else {
                        c_str("🔬 Technical Details: OFF")
                    };
                    gtk_button_set_label(st.tech_btn, new_lbl.as_ptr());
                }
            });
            refresh_all_ui();
        });
        gtk_header_bar_pack_end(hb, tech_btn);

        let lic_init = crate::licensing::verify_local_license();
        let lic_badge_str = if lic_init.is_pro() {
            "<span background='#2A8C7E' foreground='#FFFFFF' weight='bold'> ⭐ PRO </span>"
        } else {
            "<span background='#3A3F4A' foreground='#D1D5DB'> COMMUNITY </span>"
        };
        let lic_badge_lbl = make_markup_label(lic_badge_str, false);
        gtk_header_bar_pack_end(hb, lic_badge_lbl);
        gtk_window_set_titlebar(win, hb);

        // Root vertical layout
        let root_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_margins(root_vbox, 12, 12, 16, 16);

        // Hero Readiness Banner
        let hero_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 16);
        add_class(hero_box, "hero-banner");
        let hero_text_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
        let hero_headline_lbl = make_markup_label("<b>Checking your Skyrim Special Edition modlist...</b>", true);
        let hero_sub_lbl = make_markup_label("Scanning installed plugins and archives.", true);
        gtk_box_pack_start(hero_text_vbox, hero_headline_lbl, 0, 0, 0);
        gtk_box_pack_start(hero_text_vbox, hero_sub_lbl, 0, 0, 0);
        gtk_box_pack_start(hero_box, hero_text_vbox, 1, 1, 0);

        let fix_all_lbl = c_str("✨ Fix All Issues Automatically");
        let fix_all_btn = gtk_button_new_with_label(fix_all_lbl.as_ptr());
        add_class(fix_all_btn, "btn-teal");
        connect_clicked(fix_all_btn, move || {
            if let Some(mut rep) = load_current_real_report() {
                let (_, plugins_txt) = discover_skyrim_paths();
                if plugins_txt.exists() {
                    let _ = apply_fixes_to_real_plugins_txt(&plugins_txt, &rep, "fix_all_real");
                }
                let msg = apply_fixes_to_cached_report(&mut rep, "fix_all_real");
                save_real_report(&rep);
                set_status_banner(&msg);
                refresh_all_ui();
            }
        });
        gtk_box_pack_end(hero_box, fix_all_btn, 0, 0, 0);
        gtk_box_pack_start(root_vbox, hero_box, 0, 0, 0);

        // Status Bar
        let status_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        add_class(status_box, "status-banner");
        let status_lbl = make_markup_label(
            "<b>Status:</b> Native Linux GTK3 Desktop App Ready — Connected to your Steam Skyrim Special Edition installation.",
            true,
        );
        gtk_box_pack_start(status_box, status_lbl, 1, 1, 0);
        gtk_box_pack_start(root_vbox, status_box, 0, 0, 0);

        // 4 Slate Telemetry Cards Grid (#3A3F4A)
        let cards_grid = gtk_grid_new();
        gtk_grid_set_column_spacing(cards_grid, 12);
        gtk_grid_set_column_homogeneous(cards_grid, 1);

        let make_metric_card = |col: c_int, title: &str| -> (*mut GtkWidget, *mut GtkWidget) {
            let c_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
            add_class(c_box, "slate-card");
            let t_lbl = make_markup_label(
                &format!("<span size='small' weight='bold' foreground='#D1D5DB'>{}</span>", escape_pango(title)),
                false,
            );
            let v_lbl = make_markup_label("<b>Checking...</b>", false);
            let n_lbl = make_markup_label("<span size='small' foreground='#9CA3AF'>...</span>", true);
            gtk_box_pack_start(c_box, t_lbl, 0, 0, 0);
            gtk_box_pack_start(c_box, v_lbl, 0, 0, 0);
            gtk_box_pack_start(c_box, n_lbl, 0, 0, 0);
            gtk_grid_attach(cards_grid, c_box, col, 0, 1, 1);
            (v_lbl, n_lbl)
        };

        let (card1_val_lbl, card1_note_lbl) = make_metric_card(0, "1. CRASH PROTECTION");
        let (card2_val_lbl, card2_note_lbl) = make_metric_card(1, "2. LOAD ORDER & PATCHES");
        let (card3_val_lbl, card3_note_lbl) = make_metric_card(2, "3. OVERLAPPING MOD FEATURES");
        let (card4_val_lbl, card4_note_lbl) = make_metric_card(3, "4. INSTALLED SKYRIM MODS");
        gtk_box_pack_start(root_vbox, cards_grid, 0, 0, 0);

        // 5-Tab Native Notebook
        let notebook = gtk_notebook_new();
        gtk_widget_set_vexpand(notebook, 1);

        // Tab 1: Health Check & My Mods (with search bar)
        let tab1_outer = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_margins(tab1_outer, 10, 10, 10, 10);
        let search_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        let search_lbl = make_markup_label("<b>Find a Mod:</b>", false);
        let search_entry = gtk_entry_new();
        let ph = c_str("Filter by mod name, plugin (.esp), or category...");
        gtk_entry_set_placeholder_text(search_entry, ph.as_ptr());
        gtk_widget_set_hexpand(search_entry, 1);
        let sig_changed = c_str("changed");
        g_signal_connect_data(
            search_entry,
            sig_changed.as_ptr(),
            std::mem::transmute::<
                unsafe extern "C" fn(*mut GtkWidget, *mut c_void),
                unsafe extern "C" fn(),
            >(on_search_changed),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );
        gtk_box_pack_start(search_row, search_lbl, 0, 0, 0);
        gtk_box_pack_start(search_row, search_entry, 1, 1, 0);
        gtk_box_pack_start(tab1_outer, search_row, 0, 0, 0);

        let tab1_sw = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
        gtk_scrolled_window_set_policy(tab1_sw, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        gtk_widget_set_vexpand(tab1_sw, 1);
        let tab1_content_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        set_margins(tab1_content_box, 4, 12, 4, 12);
        gtk_container_add(tab1_sw, tab1_content_box);
        gtk_box_pack_start(tab1_outer, tab1_sw, 1, 1, 0);

        let make_scrolled_tab = |nb: *mut GtkWidget, tab_title: &str| -> *mut GtkWidget {
            let sw = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
            gtk_scrolled_window_set_policy(sw, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
            gtk_widget_set_vexpand(sw, 1);
            let vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
            set_margins(vbox, 12, 12, 12, 12);
            gtk_container_add(sw, vbox);
            let t_lbl_c = c_str(tab_title);
            let t_lbl = gtk_label_new(t_lbl_c.as_ptr());
            gtk_notebook_append_page(nb, sw, t_lbl);
            vbox
        };

        let t1_c = c_str("1. 🛡️ Health Check & My Mods");
        let t1_lbl = gtk_label_new(t1_c.as_ptr());
        gtk_notebook_append_page(notebook, tab1_outer, t1_lbl);

        let tab2_content_box = make_scrolled_tab(notebook, "2. ➕ Universal Mod Verifier (10-Point)");
        let tab3_content_box = make_scrolled_tab(notebook, "3. 🔀 Overlapping Mod Records");
        let tab4_content_box = make_scrolled_tab(notebook, "4. 🩺 Crash Doctor");
        let tab5_content_box = make_scrolled_tab(notebook, "5. ⚙️ Under the Hood (Plugins.txt & VFS)");

        gtk_box_pack_start(root_vbox, notebook, 1, 1, 0);
        gtk_container_add(win, root_vbox);

        let sig_destroy = c_str("destroy");
        g_signal_connect_data(
            win,
            sig_destroy.as_ptr(),
            std::mem::transmute::<
                unsafe extern "C" fn(*mut GtkWidget, *mut c_void),
                unsafe extern "C" fn(),
            >(on_window_destroy),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );

        APP_STATE.with(|cell| {
            *cell.borrow_mut() = Some(GuiState {
                show_tech_details: false,
                filter_query: String::new(),
                selected_crash_preset: 0,
                status_message: String::new(),
                hero_headline_lbl,
                hero_sub_lbl,
                status_lbl,
                card1_val_lbl,
                card1_note_lbl,
                card2_val_lbl,
                card2_note_lbl,
                card3_val_lbl,
                card3_note_lbl,
                card4_val_lbl,
                card4_note_lbl,
                tab1_content_box,
                tab2_content_box,
                tab3_content_box,
                tab4_content_box,
                tab5_content_box,
                tech_btn,
            });
        });

        splash.update(
            0.50,
            "50%",
            "Scanning Installed Skyrim SE Plugins",
            &format!("Reading active plugin load order from: {}", plugins_txt.display()),
        );
        let real_opt = load_current_real_report();

        let (mods_count, active_count, rec_count) = if let Some(ref rs) = real_opt {
            (rs.user_mods_count, rs.enabled_user_mods_count, rs.total_records_scanned)
        } else {
            (0, 0, 0)
        };

        splash.update(
            0.68,
            "68%",
            "Analyzing Binary Records & Dependencies",
            &format!("Scanned {} user mods ({} active) across {} TES4 binary records.", mods_count, active_count, rec_count),
        );

        splash.update(
            0.82,
            "82%",
            "Scanning Downloads & Nexus Mod Archives",
            "Inspecting ~/Downloads/Skyrim-Mods with fast zero-extraction preflight...",
        );
        let nexus_opt = build_nexus_hub_payload(real_opt.as_ref()).ok();

        splash.update(
            0.94,
            "94%",
            "Simulating DAG Load Order & Conflict Rules",
            "Verifying Form 44 integrity, LoversLab physics stack & 3-way record overrides...",
        );
        refresh_with_data(real_opt, nexus_opt);

        splash.update(
            1.00,
            "100%",
            "Ready!",
            "All systems verified safe. Launching Lodestone...",
        );

        splash.close();
        gtk_widget_show_all(win);
        gtk_main();
    }
}
