//! Print the worked-case comparison table (labels, totals, offers) and the day-one rows.
//! Usage: `cargo run -p tp-domain --example worked_case [fixture_dir]`.

use std::path::PathBuf;

use tp_domain::{Catalog, PlanOptions, format_minor, plan, testkit, validate_brief};

fn main() -> anyhow::Result<()> {
    let (cat, source) = match std::env::args().nth(1) {
        Some(dir) => (Catalog::load(&PathBuf::from(&dir))?, dir),
        None => (
            testkit::worked_catalog(),
            "in-code testkit::worked_catalog()".to_string(),
        ),
    };
    let opts = PlanOptions {
        run_seed: "worked-case".into(),
        ..Default::default()
    };
    for cap in [120_000i64, 100_000] {
        let mut brief = testkit::worked_brief();
        brief.budget.minor = cap;
        let trip =
            validate_brief(&brief, testkit::today()).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let out = plan(&cat, &trip, &opts);
        println!("Catalog: {source}");
        println!(
            "Cap: {}  (clock {}, today {})",
            format_minor(cap, "USD"),
            testkit::CLOCK,
            testkit::today()
        );
        println!(
            "{:<18} {:>14} {:>12}  offers",
            "label", "cash_minor", "holds_minor"
        );
        for v in &out.variants {
            println!(
                "{:<18} {:>14} {:>12}  {}",
                v.label.as_str(),
                v.cash_total_minor,
                v.holds_total_minor,
                v.offer_ids.join(", ")
            );
        }
        for m in &out.missing_labels {
            println!(
                "{:<18} {:>14} {:>12}  {}",
                m.label.as_str(),
                serde_json::to_string(&m.reason_code)?
                    .trim_matches('"')
                    .to_string(),
                "-",
                m.reason
            );
        }
        if cap == 120_000
            && let Some(v) = out.variants.first()
        {
            println!(
                "\nDay rows for {} (variant {}):",
                v.label.as_str(),
                v.variant_id
            );
            for day in &v.days {
                println!("  {} · {}", day.date, day.borough);
                for r in &day.rows {
                    println!(
                        "    {}–{}  {:>4} min  {:<7} {}",
                        &r.start_local[11..],
                        &r.end_local[11..],
                        r.duration_min,
                        format!("{:?}", r.kind).to_lowercase(),
                        r.title
                    );
                }
            }
        }
        println!();
    }
    Ok(())
}
