use crate::person::Person;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(serde::Deserialize)]
pub struct Job {
    pub education: u8,
    pub skill: usize,
    pub minimum: u8,
    pub site: String,
    pub adult: bool,
    pub vanilla: Vec<String>,
}
pub fn jobs() -> &'static BTreeMap<String, Job> {
    static JOBS: OnceLock<BTreeMap<String, Job>> = OnceLock::new();
    JOBS.get_or_init(|| {
        serde_json::from_str(include_str!("../../content/professions.json")).unwrap()
    })
}
pub fn mapped(job: &str) -> String {
    let key = job.strip_prefix("minecraft:").unwrap_or(job);
    jobs()
        .iter()
        .find(|(_, j)| j.vanilla.iter().any(|k| k == key))
        .map_or("none", |(k, _)| k.as_str())
        .into()
}
impl Job {
    pub fn eligible(&self, p: &Person, site: &str) -> bool {
        (!self.adult || p.age >= 18)
            && p.education >= self.education
            && p.skills.get(self.skill).is_some_and(|s| *s >= self.minimum)
            && site == self.site
    }
}
#[test]
fn professions() {
    assert_eq!(jobs().len(), 12);
    assert_eq!(mapped("minecraft:farmer"), "farmer");
    let p = Person::new(1, &Default::default(), 1);
    assert!(jobs()["worker"].eligible(&p, "mill"));
    assert!(!jobs()["pilot"].eligible(&p, "airport"));
}
