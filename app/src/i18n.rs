//! Natural bilingual UI copy (Bahasa Indonesia & English) without robotic phrasing or em/en dashes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }

    pub fn from_opt(s: Option<&str>) -> Lang {
        match s {
            Some("id") => Lang::Id,
            _ => Lang::En,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Text {
    // Topbar
    pub startup: &'static str,
    pub setup: &'static str,
    pub scan: &'static str,
    pub scanning: &'static str,
    pub bypass: &'static str,
    pub bypassed: &'static str,
    pub waiting_vm: &'static str,
    pub asio_off: &'static str,
    pub vm_off: &'static str,

    // Strips & Active Workspace
    pub insert: &'static str,
    pub sleep_toggle: &'static str,
    pub sleeping_state: &'static str,
    pub chain_heading: &'static str,
    pub open_ui: &'static str,
    pub empty_short: &'static str,
    pub plugin_singular: &'static str,
    pub filter_all: &'static str,
    pub no_plugins: &'static str,
    pub add_plugin: &'static str,
    pub close: &'static str,
    pub filter_placeholder: &'static str,
    pub run_scan_first: &'static str,
    pub no_match: &'static str,

    // Right-pane insert status subtitle
    pub insert_active_sub: &'static str,
    pub insert_bypassed_sub: &'static str,

    // Footer & Folders
    pub folders_prefix: &'static str,
    pub plugins_word: &'static str,
    pub plugin_folders: &'static str,
    pub default_paths_only: &'static str,
    pub add: &'static str,

    // Tray menu
    pub tray_open: &'static str,
    pub tray_guide: &'static str,
    pub tray_toggle_s1: &'static str,
    pub tray_toggle_s2: &'static str,
    pub tray_bypass: &'static str,
    pub tray_autostart: &'static str,
    pub tray_quit: &'static str,

    // Guided Onboarding / Setup Wizard
    pub guide_title: &'static str,
    pub step_of: &'static str,
    pub back: &'static str,
    pub next: &'static str,
    pub finish_btn: &'static str,

    // Step 1: Language
    pub s1_heading: &'static str,
    pub s1_body: &'static str,

    // Step 2: Check Audio Engine
    pub s2_heading: &'static str,
    pub s2_body_win: &'static str,
    #[cfg(not(windows))]
    pub s2_body_linux: &'static str,
    pub s2_vm_missing: &'static str,
    pub s2_vm_stopped: &'static str,
    pub s2_vm_standard: &'static str,
    pub s2_vm_ready: &'static str,
    pub s2_asio_ok: &'static str,
    pub s2_asio_wait: &'static str,
    pub s2_conflict_prefix: &'static str,
    pub s2_conflict_suffix: &'static str,
    pub s2_open_vm: &'static str,
    pub s2_recheck: &'static str,

    // Step 3: Pick strips & Auto-Connect
    pub s3_heading: &'static str,
    pub s3_body: &'static str,
    pub s3_no_device: &'static str,
    pub s3_safety: &'static str,
    pub s3_connect_btn: &'static str,
    pub s3_connecting: &'static str,
    pub s3_connected_msg: &'static str,
    pub s3_reconnecting_msg: &'static str,

    // Step 4: Plugins & Startup
    pub s4_heading: &'static str,
    pub s4_body: &'static str,
    pub s4_vst_folder: &'static str,
    pub s4_open_folder: &'static str,
    pub s4_rescan: &'static str,
    pub s4_amp_found: &'static str,
    pub s4_amp_missing: &'static str,
    pub s4_startup_label: &'static str,
    pub s4_startup_desc: &'static str,
    pub s4_on: &'static str,
    pub s4_off: &'static str,

    // Toasts
    pub toast_startup_on: &'static str,
    pub toast_startup_off: &'static str,
    pub toast_folder_added: &'static str,
    pub toast_removed_prefix: &'static str,
    pub toast_added_prefix: &'static str,
    pub toast_sleep_on: &'static str,
    pub toast_sleep_off: &'static str,
    pub toast_reconnecting: &'static str,
    pub toast_starting_vm: &'static str,
}

pub fn tr(lang: Lang) -> &'static Text {
    match lang {
        Lang::En => &EN,
        Lang::Id => &ID,
    }
}

static EN: Text = Text {
    startup: "Startup",
    setup: "Setup",
    scan: "Scan",
    scanning: "...",
    bypass: "Bypass",
    bypassed: "Bypassed",
    waiting_vm: "Waiting VM",
    asio_off: "Audio Off",
    vm_off: "VM Off",

    insert: "INSERT",
    sleep_toggle: "SLEEP",
    sleeping_state: "SLEEP",
    chain_heading: "Plugin Chain",
    open_ui: "Open UI",
    empty_short: "Empty",
    plugin_singular: "plugin",
    filter_all: "All",
    no_plugins: "No plugins loaded on this channel.",
    add_plugin: "Add Plugin",
    close: "Close",
    filter_placeholder: "Type plugin name...",
    run_scan_first: "Click Scan first.",
    no_match: "No plugin matches.",

    insert_active_sub: "Insert active",
    insert_bypassed_sub: "Insert bypassed",

    folders_prefix: "Folders",
    plugins_word: "plugins",
    plugin_folders: "Plugin Folders",
    default_paths_only: "Using default plugin folders only.",
    add: "Add",

    tray_open: "Open Thaaan Host",
    tray_guide: "Setup Guide",
    tray_toggle_s1: "Toggle Input 1 Insert",
    tray_toggle_s2: "Toggle Input 2 Insert",
    tray_bypass: "Bypass All Plugins",
    tray_autostart: "Run in System Tray on Startup",
    tray_quit: "Quit",

    guide_title: "Setup Guide",
    step_of: "Step",
    back: "Back",
    next: "Next",
    finish_btn: "Done, Open Rack",

    s1_heading: "Choose your language",
    s1_body: "Pick the language you prefer before we connect your audio setup. You can switch anytime inside Setup.",

    s2_heading: "Check your audio app",
    s2_body_win: "Thaaan Host works with Voicemeeter Banana or Potato. Let's make sure it's open and no other plugin host is holding the line.",
    #[cfg(not(windows))]
    s2_body_linux: "On Linux, Thaaan Host connects straight to PipeWire or JACK without Voicemeeter.",
    s2_vm_missing: "Voicemeeter Banana or Potato wasn't found yet. Install it first from VB-Audio.",
    s2_vm_stopped: "Voicemeeter is installed, just not open right now.",
    s2_vm_standard: "Voicemeeter Standard doesn't support plugin inserts. Please switch to Banana or Potato.",
    s2_vm_ready: "Ready and running.",
    s2_asio_ok: "Audio link is active.",
    s2_asio_wait: "Not linked yet. We will link it in the next step.",
    s2_conflict_prefix: "Close ",
    s2_conflict_suffix: " first so only one plugin host uses Voicemeeter.",
    s2_open_vm: "Open Voicemeeter",
    s2_recheck: "Check Again",

    s3_heading: "Choose which inputs get plugins",
    s3_body: "Pick the inputs you want to run through Thaaan Host, then click Connect Automatically.",
    s3_no_device: "No mic or device picked yet",
    s3_safety: "Only the Insert line is turned on. Your EQ, Gain, Comp, Gate, and speaker routing stay exactly as you set them.",
    s3_connect_btn: "Connect Automatically",
    s3_connecting: "Connecting...",
    s3_connected_msg: "Connected! Your audio is flowing through Thaaan Host.",
    s3_reconnecting_msg: "Lines updated. Finishing audio handshake...",

    s4_heading: "Plugins and automatic start",
    s4_body: "Add plugins like Thaaan Amp into the VST3 folder, then choose whether Thaaan Host should wait quietly in your system tray.",
    s4_vst_folder: "VST3 Plugin Folder",
    s4_open_folder: "Open Folder",
    s4_rescan: "Scan Again",
    s4_amp_found: "Thaaan Amp detected.",
    s4_amp_missing: "Drop any .vst3 plugin here, then click Scan Again.",
    s4_startup_label: "Run quietly in the tray when Windows starts",
    s4_startup_desc: "Closing the window keeps your mic and guitar running in the background.",
    s4_on: "ON",
    s4_off: "OFF",

    toast_startup_on: "Will start quietly in tray.",
    toast_startup_off: "Removed from startup.",
    toast_folder_added: "Folder added.",
    toast_removed_prefix: "Removed ",
    toast_added_prefix: "Added ",
    toast_sleep_on: "Auto-sleep turned on for this input.",
    toast_sleep_off: "This input stays awake all the time.",
    toast_reconnecting: "Reconnecting audio...",
    toast_starting_vm: "Opening Voicemeeter...",
};

static ID: Text = Text {
    startup: "Startup",
    setup: "Setup",
    scan: "Scan",
    scanning: "...",
    bypass: "Bypass",
    bypassed: "Bypassed",
    waiting_vm: "Tunggu VM",
    asio_off: "Audio Mati",
    vm_off: "VM Mati",

    insert: "INSERT",
    sleep_toggle: "SLEEP",
    sleeping_state: "SLEEP",
    chain_heading: "Rantai Plugin",
    open_ui: "Buka UI",
    empty_short: "Kosong",
    plugin_singular: "plugin",
    filter_all: "Semua",
    no_plugins: "Belum ada plugin di kanal ini.",
    add_plugin: "Tambah Plugin",
    close: "Tutup",
    filter_placeholder: "Ketik nama plugin...",
    run_scan_first: "Klik Scan dulu.",
    no_match: "Plugin nggak ketemu.",

    insert_active_sub: "Insert aktif",
    insert_bypassed_sub: "Insert mati",

    folders_prefix: "Folder",
    plugins_word: "plugin",
    plugin_folders: "Folder Plugin",
    default_paths_only: "Baru pakai folder bawaan Windows.",
    add: "Tambah",

    tray_open: "Buka Thaaan Host",
    tray_guide: "Panduan Setup",
    tray_toggle_s1: "Nyalain/Matiin Insert Input 1",
    tray_toggle_s2: "Nyalain/Matiin Insert Input 2",
    tray_bypass: "Bypass Semua Plugin",
    tray_autostart: "Jalan di System Tray pas Nyala",
    tray_quit: "Keluar",

    guide_title: "Panduan Setup",
    step_of: "Langkah",
    back: "Balik",
    next: "Lanjut",
    finish_btn: "Selesai, Buka Rack",

    s1_heading: "Pilih bahasa dulu",
    s1_body: "Biar gampang diikuti, pilih bahasa yang paling nyaman buat kamu. Nanti bisa diganti kapan aja dari tombol Setup.",

    s2_heading: "Cek aplikasi audio kamu",
    s2_body_win: "Thaaan Host cocoknya buat Voicemeeter Banana atau Potato. Kita cek dulu apakah sudah kebuka dan nggak bentrok sama host lain.",
    #[cfg(not(windows))]
    s2_body_linux: "Di Linux, Thaaan Host langsung nyambung ke PipeWire atau JACK tanpa Voicemeeter.",
    s2_vm_missing: "Voicemeeter Banana atau Potato belum ketemu. Install dulu dari VB-Audio.",
    s2_vm_stopped: "Voicemeeter sudah ada, cuma belum kebuka sekarang.",
    s2_vm_standard: "Voicemeeter Standard nggak punya jalur Insert buat plugin. Pindah ke Banana atau Potato ya.",
    s2_vm_ready: "Sudah aktif dan siap.",
    s2_asio_ok: "Jalur audio sudah nyambung.",
    s2_asio_wait: "Belum nyambung. Di langkah berikutnya kita sambungin otomatis.",
    s2_conflict_prefix: "Tutup ",
    s2_conflict_suffix: " dulu ya, biar Voicemeeter nggak rebutan.",
    s2_open_vm: "Buka Voicemeeter",
    s2_recheck: "Cek Ulang",

    s3_heading: "Pilih input yang mau dikasih plugin",
    s3_body: "Centang input yang aktif (misalnya mic atau gitar), terus klik Sambungkan Otomatis.",
    s3_no_device: "Belum ada mic atau alat yang dipilih",
    s3_safety: "Yang diubah cuma jalur Insert aja. EQ, Gain, Comp, Gate, dan arah suara kamu tetap aman nggak kesentuh.",
    s3_connect_btn: "Sambungkan Otomatis",
    s3_connecting: "Menyambungkan...",
    s3_connected_msg: "Berhasil nyambung! Suara kamu sudah lewat Thaaan Host.",
    s3_reconnecting_msg: "Jalur sudah aktif. Lagi menyelesaikan sambungan audio...",

    s4_heading: "Plugin dan jalan otomatis",
    s4_body: "Taruh plugin seperti Thaaan Amp di folder VST3. Kamu juga bisa bikin Thaaan Host standby pelan di system tray tiap komputer nyala.",
    s4_vst_folder: "Folder Plugin VST3",
    s4_open_folder: "Buka Folder",
    s4_rescan: "Scan Ulang",
    s4_amp_found: "Thaaan Amp sudah ketemu.",
    s4_amp_missing: "Salin file .vst3 ke sini, lalu klik Scan Ulang.",
    s4_startup_label: "Ikut jalan di system tray pas komputer nyala",
    s4_startup_desc: "Kalau jendela ditutup (X), suara mic dan gitar tetap aman jalan di belakang layar.",
    s4_on: "AKTIF",
    s4_off: "MATI",

    toast_startup_on: "Aktif: ikut jalan di system tray.",
    toast_startup_off: "Dihapus dari startup.",
    toast_folder_added: "Folder ditambahkan.",
    toast_removed_prefix: "Dihapus: ",
    toast_added_prefix: "Ditambahkan: ",
    toast_sleep_on: "Auto-sleep nyala untuk input ini.",
    toast_sleep_off: "Input ini selalu aktif terus.",
    toast_reconnecting: "Menyambungkan ulang audio...",
    toast_starting_vm: "Membuka Voicemeeter...",
};
