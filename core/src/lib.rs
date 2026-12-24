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
pub mod budget;
pub mod consumption;
pub mod enterprise;
pub mod labor;
pub mod ledger;
pub mod market;
pub mod offline;
pub mod person;
pub mod professions;
pub mod property;
pub mod school;
pub mod trade;
