//! Põe o ícone, a versão e o manifesto dentro do executável do Windows.

fn main() {
    println!("cargo::rerun-if-changed=pacotes/windows");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("pacotes/windows/pomodoro.ico")
        .set_manifest_file("pacotes/windows/pomodoro.manifest")
        .set("FileDescription", "Pomodoro")
        .set("ProductName", "Pomodoro")
        .set("LegalCopyright", "© 2026 Lucas Renan Cardoso Vidal");
    if let Err(e) = resource.compile() {
        // Só falta o ícone: dá para conferir o código fora do Windows.
        println!("cargo::warning=recursos do Windows não incluídos: {e}");
    }
}
