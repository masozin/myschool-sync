// Jendela konsol hitam tidak ditampilkan di Windows rilis.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    sinkron_myschool_lib::run()
}
