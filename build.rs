//! Adds the icon and the version details to the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico");
    // Task Manager shows the description as the name of the program.
    resource.set("FileDescription", "Wavling");
    resource.set("ProductName", "Wavling");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=the program will have no icon: {error}");
    }
}
