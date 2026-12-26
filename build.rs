fn main() {
    let mut r = winresource::WindowsResource::new();
    r.set_icon("icon.ico");
    r.compile().expect("icon");
}
