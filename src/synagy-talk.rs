//! `synagy-talk` is `scode talk`. See `talk.rs`.

mod near;

fn main() {
    near::start("synagy-talk", &["talk"]);
}
