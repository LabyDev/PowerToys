//! Pure summary numbers for the scan report, so the console code in `ui.rs`
//! only has to print them (and the sums can be unit tested).

use crate::plan::FilePlan;

/// Sums over all scanned files.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub struct Totals {
    /// Every bookmark found.
    pub bookmarks: usize,
    /// Old ids that will be rewritten.
    pub convert: usize,
    /// Ids that already are in the 4.0 format.
    pub up_to_date: usize,
    /// Ids whose file could not be found.
    pub not_found: usize,
    /// Files that will be rewritten.
    pub files_changed: usize,
}

/// Adds up the counts of every plan.
pub fn totals(plans: &[FilePlan]) -> Totals {
    let mut sum = Totals::default();
    for plan in plans {
        let c = plan.counts;
        sum.convert += c.converted;
        sum.up_to_date += c.already_new;
        sum.not_found += c.not_found;
        if plan.new_text.is_some() {
            sum.files_changed += 1;
        }
    }
    sum.bookmarks = sum.convert + sum.up_to_date + sum.not_found;
    sum
}
