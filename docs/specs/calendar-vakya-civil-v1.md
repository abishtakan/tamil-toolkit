# Vākyakaraṇa classical civil and panchangam profile v1

Status: implementation contract and independent vectors are frozen; suite
`calendar_vakya_civil.jsonl` remains **planned** pending calendar-owner review.
This is an unmodified mathematical profile of the 1962 Vākyakaraṇa with
Laghuprakāśikā, not a Pambu, Arcot, Srirangam, or current publisher edition.
Its outputs are the classical model's results and make no claim of current
publisher equivalence or modern physical accuracy.

## Definition and references

- Definition ID: `vakyakarana-1962-laghuprakashika-civil-ujjain-mean-sunrise-v1`.
- Primary: *Vākyakaraṇa with Sundararāja's Laghuprakāśikā*, eds. T. S.
  Kuppanna Sastri and K. V. Sarma, 1962. Scan SHA-256:
  `27b4f655dc3ce19727b58df08a8be120c39c3db896eeeb3182fe6ecab57b3eab`.
  The scanned pages are image-only and the relevant equations/examples were
  visually checked at printed pp. 250–257 (PDF pp. 287–294), xvi (PDF p. 23),
  and 267–269 (PDF pp. 304–306).
- The Kali epoch's proleptic Gregorian equivalence and day-number convention
  are independently pinned by A. K. Bag, “Ahargaṇa and Weekdays as per Modern
  Sūryasiddhānta,” *Indian Journal of History of Science* 36(1–2), 2001, p. 63.
- R. Venketeswara Pai, “The rationale for Śrīrguṇamitrādivākyas as described
  in the Laghuprakāśikā,” *Journal of Astronomical History and Heritage* 22(3),
  2019, pp. 545–552, is an independent mathematical cross-check for the
  ahargaṇa and solar-transit derivation. It is not a source for publisher
  substitutions or a replacement for the primary edition.
- The 1962 edition's redistribution terms have not been established. The
  implementation encodes equations and compact table data; it does not bundle
  scan pages or source prose. Release promotion of the tables remains subject
  to the existing provenance/license review.

## Station, civil day, and coverage

The sole station is `ujjain`, fixed to the edition's Ujjain reference meridian
and to modern station coordinates 23°11′N, 75°47′E (IMD station metadata).
The civil day label is the proleptic-Gregorian date at Ujjain's **mean
sunrise**, not midnight and not a calculated local horizon sunrise. One Kali
day increments at that mean-sunrise boundary. Kali day zero is Friday,
3102 BCE-01-23 in proleptic Gregorian notation (astronomical year −3101),
06:00 local mean time at Ujjain. Its ordinal relative to Gregorian
0001-01-01 day zero is −1,132,960; the independent epoch source gives Julian
day number 588466 for this sunrise. The source's local mean time is not silently
treated as Indian Standard Time.

Date conversion has the exact Gregorian input domain 0001-03-12 through
9999-12-31. The first date is the source-model Chithirai 1 for solar year 1;
earlier Gregorian dates precede the finite year-number domain. The Saka elapsed
year is found by matching the source ahargaṇa
year-start boundaries, not by assuming a Gregorian year plus a constant. The
ahargaṇa equation is evaluated in rational arithmetic and rounded to the
nearest vināḍi (24 seconds).

### Day/night rule for the new year and month starts

The mean-solar civil day starts at mean sunrise. Its first 30 nāḍi are daytime
and its last 30 are night (`daytime_end_nadi` in the canonical data). An
ingress in the daytime opens the month on the civil date it falls in. An
ingress at night opens the month on the next civil date. The rule is the same
for Chithirai 1 and for the other eleven month starts.

The primary edition gives it as follows:

- Printed p. 250, note 3: “The Kali days are usually computed for sunrise, so
  as to be full days. For this purpose the fraction is left out or considered
  as full, according as the New Year begins in the daytime or night-time.”
- Printed p. 251, for Saka 1869: the Saṅkramaṇa “is at nāḍis 40-19 and it is
  night. So the Kali days to the end of the day is 18,43,824 … The New Year's
  day is Monday.” That Monday is 1947-04-14.
- Printed p. 251, continuing: “The days gone from the beginning of the year to
  the end of the month of Siṃha is 156. Adding this and 24 days gone in the
  month of Kanyā, we have 18,44,004, the Kali days to the end of the 24th
  Kanyā.”
- Printed p. 257, verse 19b: values computed for a whole number of Kali days
  “are for the end of the day, (i.e. for the beginning of the next day)”.

So 1,844,004 days are gone when the 24th Kanyā *ends*, which is the mean
sunrise of 1947-10-11. The 24th Kanyā is 1947-10-10, and 1947-10-11 is the
25th. That year's Kanyā ingress is at 7 nāḍi 3 vināḍi, in the daytime: the
day/night rule gives the printed 156 days to the end of Siṃha, and moving the
ingress to the next sunrise would give 157.

Note 3 states the rule for the new year. Its use for the other months rests on
that printed 156, and on these published dates, each of which follows a daytime
ingress. They corroborate the rule but do not name their almanac, so they are
not its authority:

| Civil date | Tamil date | Published in |
| --- | --- | --- |
| 2024-11-22 | Karthigai 7 | Tamil Nadu Government Gazette Extraordinary No. 375, masthead |
| 2025-01-14 | Thai 1 (Pongal) | Tamil Nadu G.O. Ms. No. 792, 2025 public holidays |
| 2025-08-27 | Avani 11 | Tamil Nadu Government Gazette No. 34, Part I, masthead |
| 2025-09-24 | Purattasi 8 | Tamil Nadu Government Gazette No. 38, Part I, masthead |
| 2026-01-14 | Margazhi 30 | Tamil Nadu Government Gazette No. 2, Part I, masthead |
| 2026-04-14 | Chithirai 1 | Tamil Nadu G.O. Ms. No. 708 and Central Bank of Sri Lanka 2026 holidays |

The edition does not say which side an ingress at exactly 30-0 belongs to.
This profile counts it as daytime, matching the Thirukanitham rule that an
ingress at or before sunset opens the same date. At this profile's one-vināḍi
resolution the case arises for 104 ingresses in solar years 1–9999. Those
between 1800 and 2200 are Aani 1860, Avani 1910, Margazhi 2007, Vaikasi 2136 and
Karthigai 2152. None of the five has been checked against a dated publication,
so their start dates rest on this choice; the other reading is one day later.

**Correction.** Toolkit 0.4.0 and earlier misread the printed example. They
took Kali day 1,844,004 as the label of the date that begins at that sunrise,
called 1947-10-11 the 24th Kanyā, and moved every ingress to the next mean
sunrise. Each month with a daytime ingress therefore started one day late, and
so did the new year in years such as 2026 and 2027. This text and the vectors
that repeated the misreading are corrected together.

`context` is exactly `{ "reference_station": "ujjain", "time_zone": ... }`.
The supported time-zone identifiers are `Asia/Kolkata` and `Asia/Colombo`;
both use UTC+05:30 for instant conversion only in their declared stable
periods. Instant and day reports accept `Asia/Kolkata` from 1947-01-01 onward
and `Asia/Colombo` from 2007-01-01 onward. Earlier timezone-history
discontinuities are outside this v1 instant contract. Date conversion is
anchored to Ujjain mean-sunrise dates; choosing a display timezone does not
move its astronomical station. Unsupported stations and zones fail explicitly.

The 1962 solar equations are annual, not restricted to the two worked Saka
years. Solar date conversion therefore covers all civil years above, subject
to exact Gregorian and integer bounds. It does not promise equivalence to a
contemporary almanac. Five-limb calculations additionally require the printed
248-row Moon model's lower Kali-day bound (1,600,984); higher days are limited
by the exact JSON integer ceiling. The current compatibility date is reported
per operation, not inferred from a property of the Gregorian calendar.

Arbitrary latitude/longitude is unsupported. The 1962 local-sunrise reduction
requires Cara, Deśāntara, and Bhujaantara. The source gives the Deśāntara
scale and Bhujaantara endpoints but not the interpolation parameter; the
longitude-linear interpolation operation remains explicitly experimental and
is not called by this profile. Consequently, true local sunrise/sunset and
other-station local-day labels are not fabricated.

## Solar date conversion

Let `y = Saka_elapsed + 3179`. The source's ahargaṇa at the beginning of the
true solar year is

```text
A = 365*y + y/4 + (5*y - 1237)/576
```

with the complete expression evaluated as a rational number. One day is 60
nāḍi and one nāḍi is 60 vināḍi. The Vākyakaraṇa's existing true-Sun function
starts at Meṣa Saṅkramaṇa and uses the 37 printed Bhūpādi corrections at
10-day intervals. Its first approximation is elapsed days/clock-fraction as
degrees, followed by the edition's table interpolation and subtraction. The
12 sign boundaries are the first 24-second vināḍi at which that source true
Sun reaches the corresponding multiple of 30 degrees. This same source model
is used for Gregorian-to-Tamil and reverse conversion; no Drik longitude,
ayanāṃśa, or modern ephemeris is substituted.

Solar month indices are 1–12 in Mesha-through-Mina order and use the existing
canonical Tamil solar month labels. `solar_year` is the Gregorian year
containing the assigned Chithirai 1. Day is a count of mean-sunrise dates from
that month ingress, starting at 1. Reverse conversion rejects absent days;
it never clamps or rolls into a following month. `tamil_month_info` returns
the Gregorian start, exclusive end, and the source-model day count.

The primary worked civil correspondence is Saka elapsed 1869 / Kali 5048:
the edition gives ahargaṇa 1,843,823-40-19, assigns the New Year's day to
Monday after the nighttime ingress, and gives 1,844,004 as the days gone at the
end of the 24th Kanyā. Bag's epoch equivalence puts that instant at the mean
sunrise of 1947-10-11, so the 24th Kanyā is 1947-10-10. The same source's true-Sun example at 180 days 19 nāḍi 41
vināḍi is 173°28′33″; its Moon example for that Kali day is 4 rāśi,
11°17′32″. These are the independent anchors in the planned vectors.

## Instant/day five-limb output

The profile's astronomy is evaluated at the specified instant after converting
the selected zone to the Ujjain reference meridian. The station offset is
longitude difference from the 82°30′E IST meridian at four minutes per degree:
Ujjain mean solar time is IST minus 26 minutes 52 seconds. All internal time
arithmetic uses integer seconds and rounds to the nearest 24-second vināḍi,
ties upward. This rounding applies only to astronomical position evaluation. Vara uses
the unrounded mean-sunrise day, so it changes at exactly 06:26:52 rather than
at a rounded vinadi carry. A civil-day scan includes its final second; rounded
transition labels carry into day offset 1 at midnight and remain ordered by
the exact underlying crossing time.

The true Sun and true Moon are computed at mean sunrises, that is, for whole
Kali days. The Sun is evaluated from the time elapsed since the latest source
Meṣa event at or before that sunrise. The Moon comes from the existing 1962
248/3031/12372-day kernel. No latitude correction or experimental Bhujaantara
is applied.

Within a day both bodies are interpolated linearly between the mean sunrise
that starts it and the next one, with integer truncation toward zero to a whole
arcsecond. This is the edition's rule at printed p. 257, verse 19b: “From this
they should be got for any time of the day by interpolation, using the
respective daily motion.” Its Example 6 takes the Sun at sunrise as
5ʳ 23°27′59″ with a daily motion of 59′36″ and gets 5ʳ 23°47′51″ at 20 nāḍi.

The motion that applies from Kali day `K` to `K+1` is the true position at
`K+1` minus the true position at `K`. The Moon kernel's `daily_motion` is a
different quantity: printed p. 254 calls it “the daily motion for the Kali day
ending 18,44,004”, the motion from `K−1` to `K`, and uses it only for the
vināḍi correction at `K`. Because each day ends at the position where the next
begins, the angles are continuous and no limb ever runs backwards.

**Correction.** Toolkit 0.4.0 and earlier advanced the Moon through the day by
the motion of the day that had just ended. Its position jumped at every mean
sunrise (by −1,063″ to +2,173″ over one 12,372-day cycle), limb end times were
wrong by up to about 71 minutes, and a limb could step back to its predecessor.

The five limb sectors use the source profile's own sidereal Sun/Moon angles:

- tithi = `floor(wrap(Moon - Sun) / 12°) + 1`, index 1–30; paksha is bright
  for 1–15 and dark for 16–30;
- nakṣatra = `floor(Moon / 13°20′) + 1`, index 1–27;
- yoga = `floor(wrap(Sun + Moon) / 13°20′) + 1`, index 1–27;
- karaṇa index = `floor(wrap(Moon - Sun) / 6°)`, index 0–59, using the seven
  cyclic names in sectors 1–56 and the four fixed cases in sectors 0, 57–59;
- vara is Friday advanced by the Kali-day number modulo seven.

Sector boundaries are right-continuous: an exact boundary belongs to the new
sector. `panchangam_at` returns the current five limbs at integer UTC Unix
seconds. `panchangam_day` returns transitions over the selected timezone's
midnight-to-midnight civil interval, rounded to nearest local minute, plus
limbs at the Ujjain mean-sunrise reference instant. The mean-sunrise label is
06:26:52 in either supported +05:30 zone (displayed minute 06:27); it is not a
claim of the true local sunrise. The sunset status is `unavailable` until the
source-defined Bhujaantara interpolation parameter is established. A day
report includes that status and reason instead of returning a fabricated
sunset or an empty success-shaped calendar.

## API and exact errors

Existing generic calendar operations dispatch by `definition_id`. Calls that
omit it through a high-level adapter keep the current Thirukanitham default.
Vakiya inputs use the exact context above; ordinary users never supply Kali
days, elapsed Mesha time, solar angles, shadow, or yojana corrections.
`calendar_profile_info` reports the definition, station, operation-specific
coverage, day boundary, equation IDs, fixed timezone assumptions, source URLs,
and the unsupported true-local-sunrise scope.

For all six generic operations the top-level request shape and exact fields
are validated first. Errors are `invalid calendar input`, `unsupported
calendar definition`, `invalid calendar context`, `unsupported location`,
`unsupported time zone`, `invalid Gregorian date`, `invalid Tamil date`, and
`outside supported calendar coverage` as applicable. Context checks precede
date-domain checks; date shape precedes profile dispatch, preserving the
shared dispatcher convention. Unknown zones/stations never fall back to the
machine locale. The planned suite validates the selected examples and
negative cases; it remains inactive until the owner separately reviews and
activates all calendar vectors.

## Still required for the full milestone

This profile is not the whole calendar milestone. The source-equation work
still must independently validate a non-flat Bhujaantara interpolation
parameter before supporting arbitrary locations or true local sunrise. The
bounded Drik lunar-phase API, both-profile solar enumeration/arithmetic,
Drik daylight periods and four official TN/SL holiday schedules are implemented.
Their calendar suites remain planned; schedule provenance, amendments and
broader year coverage remain review requirements. Tamil-script display,
sourced observances, arbitrary-location Vakiya daylight and the Thiruvalluvar-era
boundary remain open rows in the completion matrix. Do not mark the milestone complete or activate its
planned suites on the strength of these profile vectors.
