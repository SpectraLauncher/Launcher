#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
  // On Windows the sandbox starts this program again, with more rights, to prepare folders.
  match modrinth_sandbox::helper::run_default() {
    Ok(false) => {}
    Ok(true) => return,
    Err(e) => {
      eprintln!("sandbox helper: {e:#}");
      std::process::exit(1);
    }
  }
  spectra_launcher_lib::run();
}
