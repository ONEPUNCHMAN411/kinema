//! `aces2 <limit space> <peak nits>`: ACEScg `r g b` per stdin line to display-linear, for checking.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = kinema_color::aces2::Aces2::new(kinema_color::space(&a[1]).expect("space"), a[2].parse().expect("peak"));
    for l in std::io::stdin().lines().map_while(Result::ok) {
        let v: Vec<f64> = l.split_whitespace().map(|t| t.parse().expect("number")).collect();
        let o = t.apply([v[0], v[1], v[2]]);
        println!("{:.7} {:.7} {:.7}", o[0], o[1], o[2]);
    }
}
