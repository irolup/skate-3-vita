//! Lists a `files` pack: `cargo run -p vita-bake --example pack_list -- <pack> [substring]` (path and size).
fn main() {
    let mut args = std::env::args().skip(1);
    let pack = std::fs::read(args.next().expect("pack path")).expect("read the pack");
    let filter = args.next().unwrap_or_default();
    let mut total = 0;
    for (path, bytes) in vita_pack::files::from_pack(&pack).expect("a files pack") {
        if path.contains(&filter) {
            println!("{:>9}  {path}", bytes.len());
            total += bytes.len();
        }
    }
    println!("{total:>9}  total");
}
