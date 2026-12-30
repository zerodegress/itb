use anyhow::{bail, Result};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
}

pub fn parse_coordinate(raw: &str) -> Result<Coord> {
    match parse_parts(raw) {
        Some(coord) => Ok(coord),
        None => bail!(
            "invalid coordinate {:?}: expected \"x,y\" with integer coordinates",
            raw
        ),
    }
}

fn parse_parts(raw: &str) -> Option<Coord> {
    let (x_raw, y_raw) = raw.split_once(',')?;
    if y_raw.contains(',') {
        return None;
    }
    let x = x_raw.parse::<i32>().ok()?;
    let y = y_raw.parse::<i32>().ok()?;
    Some(Coord { x, y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strict_signed_pairs_without_bounds_checking() {
        assert_eq!(
            parse_coordinate("2,1").expect("coord"),
            Coord { x: 2, y: 1 }
        );
        assert_eq!(
            parse_coordinate("-1,+2").expect("coord"),
            Coord { x: -1, y: 2 }
        );
        assert_eq!(
            parse_coordinate("9,9").expect("coord"),
            Coord { x: 9, y: 9 }
        );
        assert_eq!(
            parse_coordinate("-100,42").expect("coord"),
            Coord { x: -100, y: 42 }
        );
    }

    #[test]
    fn rejects_malformed_coordinates() {
        let invalid = [
            "",
            "1",
            "1,",
            ",2",
            "1,2,3",
            " 1,2",
            "1, 2",
            "1.5,2",
            "x,2",
            "1;2",
            "999999999999,1",
        ];
        for raw in invalid {
            let error = match parse_coordinate(raw) {
                Ok(coord) => panic!("expected failure for {raw:?}, got {coord:?}"),
                Err(error) => error,
            };
            assert_eq!(
                error.to_string(),
                format!(
                    "invalid coordinate {raw:?}: expected \"x,y\" with integer coordinates"
                )
            );
        }
    }
}
