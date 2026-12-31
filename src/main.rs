#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod drives;
mod format;
mod scan;
mod settings;
mod treemap;
mod ui;

use crate::format::{format_count, format_size};
use crate::scan::start_scan;
use std::env;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

fn main() {
    let mut args = env::args().skip(1);
    if let Some(flag) = args.next() {
        if flag == "--scan" {
            let path = args.next().unwrap_or_else(|| "C:\\".into());
            run_cli_scan(&path);
            return;
        }
        if let Err(err) = ui::run_with_path(Some(flag)) {
            eprintln!("No se pudo iniciar Diskora: {err}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(err) = ui::run() {
        eprintln!("No se pudo iniciar Diskora: {err}");
        std::process::exit(1);
    }
}

fn run_cli_scan(path: &str) {
    attach_console();
    println!("Escaneando {path} …");
    let scan = start_scan(path.to_string());
    while !scan.progress.done.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(200));
    }
    let tree = scan.tree.lock().unwrap();
    let root = tree.node(0);
    println!(
        "Total: {} en {} archivos, {} carpetas",
        format_size(root.size),
        format_count(root.files as u64),
        format_count(root.dirs as u64)
    );
    println!(
        "Errores: {} · {:.1}s",
        scan.progress.errors.load(Ordering::Relaxed),
        scan.progress.started.elapsed().as_secs_f64()
    );
    println!();
    for id in tree.children_sorted(0).into_iter().take(15) {
        let node = tree.node(id);
        println!("{:>10}  {}", format_size(node.size), node.name);
    }
}

fn attach_console() {
    unsafe {
        use windows::Win32::System::Console::{AllocConsole, AttachConsole, ATTACH_PARENT_PROCESS};
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            let _ = AllocConsole();
        }
    }
}
