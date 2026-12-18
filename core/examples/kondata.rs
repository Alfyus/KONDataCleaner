//! cargo run -p kondata-core --example kondata -- [--clean] FILE...

use std::path::Path;

fn main() {
    let mut clean = false;
    for arg in std::env::args().skip(1) {
        if arg == "--clean" {
            clean = true;
            continue;
        }
        let path = Path::new(&arg);
        match kondata_core::inspect(path) {
            Ok(r) => {
                println!("{arg}  [{}]", r.format.label());
                for f in &r.fields {
                    println!(
                        "  {} {:<9} {:<28} {}",
                        if f.sensitive { "!" } else { " " },
                        f.group,
                        f.name,
                        f.value
                    );
                }
                for n in &r.notes {
                    println!("  note: {n}");
                }
            }
            Err(e) => println!("{arg}: {e}"),
        }
        if clean {
            let out = kondata_core::clean_name(path);
            match kondata_core::clean(path, &out) {
                Ok(()) => println!("  -> {}", out.display()),
                Err(e) => println!("  clean failed: {e}"),
            }
        }
    }
}
