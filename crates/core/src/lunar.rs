//! Vietnamese astronomical lunar calendar conversion (UTC+7).
use crate::date::Date;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LunarDate {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub is_leap: bool,
}

const VN_TZ_HOURS: f64 = 7.0;

fn jd_from_date(dd: i32, mm: i32, yy: i32) -> i32 {
    let a = (14 - mm) / 12;
    let y = yy + 4800 - a;
    let m = mm + 12 * a - 3;
    let mut jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045;
    if jd < 2_299_161 {
        jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - 32083;
    }
    jd
}

fn new_moon_day(k: i32, time_zone: f64) -> i32 {
    let kf = f64::from(k);
    let t = kf / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = PI / 180.0;

    let mut jd1 = 2_415_020.759_33 + 29.530_588_68 * kf + 0.000_117_8 * t2 - 0.000_000_155 * t3;
    jd1 += 0.000_33 * ((166.56 + 132.87 * t - 0.009_173 * t2) * dr).sin();

    let m = 359.2242 + 29.105_356_08 * kf - 0.000_033_3 * t2 - 0.000_003_47 * t3;
    let mpr = 306.0253 + 385.816_918_06 * kf + 0.010_730_6 * t2 + 0.000_012_36 * t3;
    let f = 21.2964 + 390.670_506_46 * kf - 0.001_652_8 * t2 - 0.000_002_39 * t3;

    let mut c1 = (0.1734 - 0.000_393 * t) * (m * dr).sin() + 0.0021 * (2.0 * m * dr).sin();
    c1 = c1 - 0.4068 * (mpr * dr).sin() + 0.0161 * (2.0 * mpr * dr).sin();
    c1 -= 0.0004 * (3.0 * mpr * dr).sin();
    c1 = c1 + 0.0104 * (2.0 * f * dr).sin() - 0.0051 * ((m + mpr) * dr).sin();
    c1 = c1 - 0.0074 * ((m - mpr) * dr).sin() + 0.0004 * ((2.0 * f + m) * dr).sin();
    c1 = c1 - 0.0004 * ((2.0 * f - m) * dr).sin() - 0.0006 * ((2.0 * f + mpr) * dr).sin();
    c1 = c1 + 0.0010 * ((2.0 * f - mpr) * dr).sin() + 0.0005 * ((2.0 * mpr + m) * dr).sin();

    let delta_t = if t < -11.0 { 0.001 + 0.000_839 * t + 0.000_226_1 * t2 - 0.000_008_45 * t3 - 0.000_000_081 * t * t3 } else { -0.000_278 + 0.000_265 * t + 0.000_262 * t2 };

    (jd1 + c1 - delta_t + 0.5 + time_zone / 24.0).floor() as i32
}

fn sun_longitude_sector(jdn: i32, time_zone: f64) -> i32 {
    let t = (f64::from(jdn) - 2_451_545.5 - time_zone / 24.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.529_10 + 35_999.050_30 * t - 0.000_155_9 * t2 - 0.000_000_48 * t * t2;
    let l0 = 280.466_45 + 36_000.769_83 * t + 0.000_303_2 * t2;
    let mut dl = (1.914_600 - 0.004_817 * t - 0.000_014 * t2) * (dr * m).sin();
    dl += (0.019_993 - 0.000_101 * t) * (dr * 2.0 * m).sin() + 0.000_290 * (dr * 3.0 * m).sin();
    let mut l = (l0 + dl) * dr;
    l -= 2.0 * PI * (l / (2.0 * PI)).floor();
    (l / PI * 6.0).floor() as i32
}

fn lunar_month_11(yy: i32, time_zone: f64) -> i32 {
    let off = jd_from_date(31, 12, yy) - 2_415_021;
    let k = (f64::from(off) / 29.530_588_853).floor() as i32;
    let mut nm = new_moon_day(k, time_zone);
    if sun_longitude_sector(nm, time_zone) >= 9 {
        nm = new_moon_day(k - 1, time_zone);
    }
    nm
}

fn leap_month_offset(a11: i32, time_zone: f64) -> i32 {
    let k = (f64::from(a11 - 2_415_021) / 29.530_588_853 + 0.5).floor() as i32;
    let mut i = 1;
    let mut arc = sun_longitude_sector(new_moon_day(k + i, time_zone), time_zone);
    loop {
        let last = arc;
        i += 1;
        arc = sun_longitude_sector(new_moon_day(k + i, time_zone), time_zone);
        if arc == last || i >= 14 {
            break;
        }
    }
    i - 1
}

/// Convert a Gregorian `Date` to the Vietnamese lunar calendar (UTC+7).
pub fn solar_to_lunar(date: Date) -> LunarDate {
    let day_number = jd_from_date(i32::from(date.d), i32::from(date.m), date.y);
    let k = (f64::from(day_number - 2_415_021) / 29.530_588_853).floor() as i32;
    let mut month_start = new_moon_day(k + 1, VN_TZ_HOURS);
    if month_start > day_number {
        month_start = new_moon_day(k, VN_TZ_HOURS);
    }
    let mut a11 = lunar_month_11(date.y, VN_TZ_HOURS);
    let mut b11 = a11;
    let lunar_year = if a11 >= month_start {
        a11 = lunar_month_11(date.y - 1, VN_TZ_HOURS);
        date.y
    } else {
        b11 = lunar_month_11(date.y + 1, VN_TZ_HOURS);
        date.y + 1
    };

    let lunar_day = day_number - month_start + 1;
    let diff = (f64::from(month_start - a11) / 29.0).floor() as i32;
    let mut lunar_leap = false;
    let mut lunar_month = diff + 11;

    if b11 - a11 > 365 {
        let leap_diff = leap_month_offset(a11, VN_TZ_HOURS);
        if diff >= leap_diff {
            lunar_month = diff + 10;
            if diff == leap_diff {
                lunar_leap = true;
            }
        }
    }

    let mut out_year = lunar_year;
    if lunar_month > 12 {
        lunar_month -= 12;
    }
    if lunar_month >= 11 && diff < 4 {
        out_year -= 1;
    }

    LunarDate { year: out_year, month: lunar_month, day: lunar_day, is_leap: lunar_leap }
}

/// Format lunar date as `(ÂL 18/11)` (with `N` suffix for leap months).
pub fn format_short(date: Date) -> String {
    let l = solar_to_lunar(date);
    if l.is_leap {
        format!("(ÂL {}/{}N)", l.day, l.month)
    } else {
        format!("(ÂL {}/{})", l.day, l.month)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_vietnamese_lunar_dates() {
        // 2026-12-26 -> 18/11/2026 ÂL
        let dec26 = solar_to_lunar(Date::new(2026, 12, 26));
        assert_eq!((dec26.day, dec26.month, dec26.year, dec26.is_leap), (18, 11, 2026, false));
        assert_eq!(format_short(Date::new(2026, 12, 26)), "(ÂL 18/11)");

        // Tết Nguyên Đán 2026: 2026-02-17 -> 1/1/2026 ÂL
        let tet2026 = solar_to_lunar(Date::new(2026, 2, 17));
        assert_eq!((tet2026.day, tet2026.month, tet2026.year, tet2026.is_leap), (1, 1, 2026, false));

        // 2025 leap month 6: 2025-07-25 -> 1/6N/2025 ÂL
        let leap6 = solar_to_lunar(Date::new(2025, 7, 25));
        assert_eq!((leap6.day, leap6.month, leap6.year, leap6.is_leap), (1, 6, 2025, true));
        assert_eq!(format_short(Date::new(2025, 7, 25)), "(ÂL 1/6N)");
    }
}
