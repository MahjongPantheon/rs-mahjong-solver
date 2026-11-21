use std::io::{self, BufRead};
fn main() {
  for line in io::stdin().lock().lines() {
    let result = line
      .map_err(|e| e.to_string())
      .and_then(|line| rs_mahjong_bot::decide_json(&line).map_err(|e| e.to_string()));
    match result {
      Ok(result) => println!("{result}"),
      Err(error) => println!("{}", serde_json::json!({"error":error})),
    }
  }
}
