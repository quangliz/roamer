fn main() {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("roamer: failed to initialize async runtime: {error}");
            std::process::exit(1);
        }
    };

    if let Err(error) = runtime.block_on(roamer::cli::run(std::env::args_os())) {
        eprintln!("roamer: {error:#}");
        std::process::exit(1);
    }
}
