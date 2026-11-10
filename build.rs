// Intègre l'icône dans Workbench.exe (explorateur, barre des tâches, raccourcis).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico").set("ProductName", "Workbench").set("FileDescription", "Workbench");
        res.compile().expect("impossible d'intégrer l'icône");
    }
}
