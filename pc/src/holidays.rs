//! Norwegian holidays and red days, for the countdown on plugins/10-klokke.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, Weekday};

use crate::lang::tr;

/// Values of `Config::countdown` that are not the id of a holiday.
pub const NEXT: &str = "next";
pub const NONE: &str = "none";

pub struct Holiday {
    pub id: &'static str,
    pub name: &'static str,
    pub greeting: &'static str,
    /// How 10-klokke looks while it counts down to this day.
    pub theme: &'static str,
    /// A day off by law.
    pub red: bool,
    pub start: NaiveDateTime,
}

fn easter(year: i32) -> NaiveDate {
    // The "anonymous Gregorian" algorithm.
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let n = h + l - 7 * ((a + 11 * h + 22 * l) / 451) + 114;
    NaiveDate::from_ymd_opt(year, (n / 31) as u32, (n % 31 + 1) as u32).unwrap()
}

fn of_year(year: i32) -> Vec<Holiday> {
    let day = |month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
    let easter = easter(year);
    let after = |days| easter + Days::new(days);
    let before = |days| easter - Days::new(days);
    // The fourth Sunday before Christmas Day falls on 27 November to 3 December.
    let advent = day(11, 27).iter_days().find(|d| d.weekday() == Weekday::Sun).unwrap();
    let (christmas, easter_wish) = (tr("God jul!", "Merry Christmas!"), tr("God påske!", "Happy Easter!"));
    let (new_year, whitsun) = (tr("Godt nytt år!", "Happy New Year!"), tr("God pinse!", "Happy Whitsun!"));
    let all = [
        ("nyttarsdag", tr("Nyttårsdag", "New Year's Day"), new_year, "nyttar", true, day(1, 1)),
        ("palmesondag", tr("Palmesøndag", "Palm Sunday"), easter_wish, "paske", true, before(7)),
        ("skjaertorsdag", tr("Skjærtorsdag", "Maundy Thursday"), easter_wish, "paske", true, before(3)),
        ("langfredag", tr("Langfredag", "Good Friday"), easter_wish, "paske", true, before(2)),
        ("paskeaften", tr("Påskeaften", "Easter Eve"), easter_wish, "paske", false, before(1)),
        ("paskedag1", tr("1. påskedag", "Easter Sunday"), easter_wish, "paske", true, easter),
        ("paskedag2", tr("2. påskedag", "Easter Monday"), easter_wish, "paske", true, after(1)),
        ("mai1", tr("Arbeidernes dag", "Labour Day"), tr("God 1. mai!", "Happy Labour Day!"), "mai1", true, day(5, 1)),
        // Before Whitsun: when both are on the same day, this one wins.
        ("mai17", tr("17. mai", "Constitution Day"), tr("Gratulerer med dagen!", "Happy 17 May!"), "mai17", true, day(5, 17)),
        ("himmelfart", tr("Kristi himmelfart", "Ascension Day"), tr("God helligdag!", "Happy holiday!"), "pinse", true, after(39)),
        ("pinsedag1", tr("1. pinsedag", "Whit Sunday"), whitsun, "pinse", true, after(49)),
        ("pinsedag2", tr("2. pinsedag", "Whit Monday"), whitsun, "pinse", true, after(50)),
        ("sankthans", tr("Sankthansaften", "Midsummer Eve"), tr("God sankthans!", "Happy Midsummer!"), "sankthans", false, day(6, 23)),
        ("advent", tr("1. søndag i advent", "Advent Sunday"), tr("God advent!", "Happy Advent!"), "jul", true, advent),
        ("julaften", tr("Julaften", "Christmas Eve"), christmas, "jul", false, day(12, 24)),
        ("juledag1", tr("1. juledag", "Christmas Day"), christmas, "jul", true, day(12, 25)),
        ("juledag2", tr("2. juledag", "Boxing Day"), christmas, "jul", true, day(12, 26)),
        ("nyttarsaften", tr("Nyttårsaften", "New Year's Eve"), new_year, "nyttar", false, day(12, 31)),
    ];
    all.map(|(id, name, greeting, theme, red, date)| {
        // Christmas is rung in at 17.
        let start = date.and_hms_opt(if id == "julaften" { 17 } else { 0 }, 0, 0).unwrap();
        Holiday { id, name, greeting, theme, red, start }
    })
    .into()
}

/// The next time for every holiday, soonest first. A day stays until it is over.
pub fn upcoming(now: NaiveDateTime) -> Vec<Holiday> {
    let mut all: Vec<Holiday> = Vec::new();
    for holiday in of_year(now.year()).into_iter().chain(of_year(now.year() + 1)) {
        if holiday.start.date() >= now.date() && !all.iter().any(|h| h.id == holiday.id) {
            all.push(holiday);
        }
    }
    all.sort_by_key(|h| h.start);
    all
}

pub fn target(choice: &str, now: NaiveDateTime) -> Option<Holiday> {
    // On New Year's Eve the wait is for midnight, so "next" goes straight to New Year's Day.
    upcoming(now).into_iter().find(|h| h.id == choice || choice == NEXT && h.id != "nyttarsaften")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> NaiveDateTime {
        text.parse().unwrap()
    }

    #[test]
    fn moving_days_are_right() {
        let dates = [(2024, "2024-03-31"), (2025, "2025-04-20"), (2026, "2026-04-05"), (2027, "2027-03-28"), (2038, "2038-04-25")];
        for (year, date) in dates {
            assert_eq!(easter(year).to_string(), date);
        }
        let day = |id| target(id, at("2026-12-28T12:00:00")).unwrap().start.date().to_string();
        assert_eq!([day("himmelfart"), day("pinsedag1"), day("advent")], ["2027-05-06", "2027-05-16", "2027-11-28"]);
    }

    #[test]
    fn counts_to_the_right_day() {
        let id = |choice, now| target(choice, at(now)).unwrap().id;
        assert_eq!(target(NEXT, at("2026-12-22T12:00:00")).unwrap().start, at("2026-12-24T17:00:00"));
        assert_eq!(id(NEXT, "2026-12-24T23:59:00"), "julaften"); // still today
        assert_eq!(id(NEXT, "2026-12-25T00:00:00"), "juledag1");
        assert_eq!(id(NEXT, "2026-12-31T12:00:00"), "nyttarsdag"); // to midnight
        assert_eq!(id("nyttarsaften", "2026-12-31T12:00:00"), "nyttarsaften");
        assert_eq!(id(NEXT, "2027-05-17T09:00:00"), "mai17"); // also Whit Monday that year
        assert_eq!(target("julaften", at("2026-12-25T00:00:00")).unwrap().start, at("2027-12-24T17:00:00"));
        assert!(target(NONE, at("2026-12-22T12:00:00")).is_none());
        assert_eq!(upcoming(at("2026-12-22T12:00:00")).len(), 18);
    }

    #[test]
    fn every_theme_is_drawn() {
        let page = include_str!("../plugins/10-klokke/index.html");
        for day in of_year(2027) {
            assert!(page.contains(&format!("\n  {}: {{ text:", day.theme)), "{} has no drawing", day.theme);
        }
    }
}
