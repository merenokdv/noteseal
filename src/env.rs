pub fn var(primary: &str, legacy: &str) -> Option<String> {
    std::env::var(primary)
        .ok()
        .or_else(|| std::env::var(legacy).ok())
}

pub fn flag(primary: &str, legacy: &str) -> bool {
    matches!(var(primary, legacy).as_deref(), Some("1"))
}

pub fn disabled(primary: &str, legacy: &str) -> bool {
    matches!(var(primary, legacy).as_deref(), Some("0"))
}
