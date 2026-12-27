mod battery;
mod overview;
mod shell;
mod simulator;

#[cfg(all(test, target_os = "linux"))]
mod screenshots;
#[cfg(test)]
mod tests;

pub use shell::{Shell, bind_keys};
