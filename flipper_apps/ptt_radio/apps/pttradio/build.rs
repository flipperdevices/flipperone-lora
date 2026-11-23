fn main() {
    // This app draws its own screen: the meters and the state panel are shapes it
    // positions in Rust, which the framework's ready-made pages cannot express.
    flipctl_app::build::compile("ui/app.slint");
}
