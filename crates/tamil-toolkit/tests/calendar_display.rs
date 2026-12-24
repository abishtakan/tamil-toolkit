use serde_json::{json, Value};
use tamil_toolkit::execute;

fn request(op: &str, input: Value) -> Value {
    execute(&json!({"op":op,"input":input})).unwrap()
}

/// The weekday a formatted date opens with, for the seven days from Sunday
/// 1947-10-05. The Vakya profile keeps this independent of the ephemeris.
fn weekday_names(script: &str) -> Vec<String> {
    (5..12)
        .map(|day| {
            let formatted = request(
                "format_tamil_date",
                json!({
                    "definition_id":"vakyakarana-1962-laghuprakashika-civil-ujjain-mean-sunrise-v1",
                    "date":{"year":1947,"month":10,"day":day},
                    "context":{"reference_station":"ujjain","time_zone":"Asia/Kolkata"},
                    "script":script, "digits":"latin", "style":"weekday_day_month_year"
                }),
            );
            let formatted = formatted.as_str().expect("formatted date");
            let (weekday, _) = formatted.split_once(", ").expect("weekday template");
            weekday.to_owned()
        })
        .collect()
}

#[test]
fn romanized_weekdays_are_the_documented_romanization_of_the_tamil_names() {
    let derived = weekday_names("tamil")
        .iter()
        .map(|name| {
            let latin = request(
                "transliterate",
                json!({"text":name,"scheme":"phonetic-v1","direction":"to_latin"}),
            );
            let mut latin = latin.as_str().expect("romanized name").to_ascii_lowercase();
            latin[..1].make_ascii_uppercase();
            latin
        })
        .collect::<Vec<_>>();
    assert_eq!(weekday_names("romanized"), derived);
}
