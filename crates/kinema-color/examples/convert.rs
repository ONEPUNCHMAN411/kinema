//! `from to r g b` per stdin line, converted values per stdout line. Used to check our maths against
//! an independent implementation.
use kinema_color::{space, Convert};
fn main() {
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let v: Vec<f64> = w[2..5].iter().map(|t| t.parse().expect("number")).collect();
        let o = Convert::new(space(w[0]).expect("from"), space(w[1]).expect("to")).rgb([v[0], v[1], v[2]]);
        println!("{:.9} {:.9} {:.9}", o[0], o[1], o[2]);
    }
}
