pub mod store;
pub type Result<T> = std::result::Result<T, String>;
pub mod cli;
pub mod clock;
pub mod population;
pub mod save;
pub mod sim;
pub mod territory;
pub mod wire {
    include!(concat!(env!("OUT_DIR"), "/sovereign.rs"));
}
pub mod person;
pub mod professions;
pub mod school;
