// TRUSTED: only tells Cargo when to rebuild; it sets no cfg, flag, environment or generated code.
fn main() {
    // sqlx::migrate! embeds the SQL at compile time, so a new migration has to rebuild.
    println!("cargo:rerun-if-changed=migrations");
}
