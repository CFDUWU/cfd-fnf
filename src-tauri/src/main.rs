// Не показываем консоль в релизной сборке на Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cfd_fnf_launcher_lib::run()
}
