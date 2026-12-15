// `sqlx::migrate!` embeds `migrations/` at compile time, but the compiler only
// watches the files that existed at the last build: a new migration alone
// would not rebuild the binary, and an image built from a reused target
// directory would ship without it. Rebuild whenever that directory changes.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
