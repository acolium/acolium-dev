use acro_platform::{ApplicationHandler, PlatformApplication, PlatformEvent};
use acro_platform_macos::MacApplication;

struct Handler;

impl ApplicationHandler for Handler {
    fn event(&mut self, event: PlatformEvent) {
        println!("{event:?}");
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    MacApplication.run(&mut Handler)?;
    Ok(())
}
