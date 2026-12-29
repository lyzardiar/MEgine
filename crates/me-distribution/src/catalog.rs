use crate::{Error, Plan, Result, active, manifest::{CMS, INDEX, MAX_ARCHIVE, MAX_MANIFEST, SUMS, verify}, transport};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Release { pub tag: String, pub version: String, pub prerelease: bool }

#[derive(Deserialize)]
struct Entry { tag_name: String, draft: bool, prerelease: bool, assets: Vec<Asset> }
#[derive(Deserialize)]
struct Asset { name: String, state: String, size: u64 }

impl Entry {
    fn size(&self, name: &str, limit: u64) -> Result<u64> {
        let mut found = self.assets.iter().filter(|asset| asset.name == name);
        let asset = found.next().ok_or(Error::Invalid("missing release asset"))?;
        if found.next().is_some() || asset.state != "uploaded" || !(1..=limit).contains(&asset.size) {
            return Err(Error::Invalid("duplicate, incomplete or oversized release asset"));
        }
        Ok(asset.size)
    }

    fn candidate(&self) -> Result<Release> {
        if self.draft { return Err(Error::Invalid("draft release")); }
        let tag = &self.tag_name;
        transport::validate_tag(tag)?;
        let version = &tag["mengine-v".len()..];
        for name in [SUMS, CMS] { self.size(name, 65536)?; }
        self.size(INDEX, MAX_MANIFEST)?;
        let prefix = format!("MEngine-Editor-{version}-win-x64-");
        let mut editors = self.assets.iter().filter(|a| a.name.starts_with(&prefix) && a.name.ends_with(".me-engine.zip"));
        let editor = editors.next().ok_or(Error::Invalid("no Windows editor package"))?;
        self.size(&editor.name, MAX_ARCHIVE)?;
        if editors.next().is_some() { return Err(Error::Invalid("ambiguous release build")); }
        Ok(Release { tag: tag.clone(), version: version.into(), prerelease: self.prerelease || version.contains('-') })
    }

    fn fetch(&self, name: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>> {
        let expected = self.size(name, max)?;
        let mut bytes = Vec::with_capacity(expected as usize);
        let actual = transport::asset(&self.tag_name, name, expected, &mut bytes, cancel, &mut |_| {})?;
        if actual != expected { return Err(Error::Invalid("release metadata size mismatch")); }
        Ok(bytes)
    }

    fn check(&self, plan: &Plan) -> Result<()> {
        if self.tag_name != plan.tag() || self.size(plan.filename(), MAX_ARCHIVE)? != plan.bytes() {
            return Err(Error::Invalid("release asset differs from signed metadata"));
        }
        Ok(())
    }
}

/// List recent public releases in publication order. An older release is accessible by exact tag.
pub fn discover(cancel: &AtomicBool) -> Result<Vec<Release>> {
    list(cancel, |page| transport::releases(page, cancel))
}

pub(super) fn list(cancel: &AtomicBool, mut fetch: impl FnMut(u32) -> Result<Vec<u8>>) -> Result<Vec<Release>> {
    let mut seen = BTreeSet::new();
    let mut releases = Vec::new();
    for page in 1..=4 {
        active(cancel)?;
        let entries: Vec<Entry> = serde_json::from_slice(&fetch(page)?).map_err(|_| Error::Invalid("malformed release list"))?;
        if entries.len() > 30 { return Err(Error::Invalid("oversized release page")); }
        for item in &entries {
            if let Ok(candidate) = item.candidate() && seen.insert(candidate.tag.clone()) { releases.push(candidate); }
        }
        if entries.len() < 30 { break; }
    }
    Ok(releases)
}

pub fn resolve(tag: &str, cancel: &AtomicBool) -> Result<Plan> {
    active(cancel)?;
    transport::validate_tag(tag)?;
    let entry: Entry = serde_json::from_slice(&transport::release(tag, cancel)?).map_err(|_| Error::Invalid("malformed release entry"))?;
    if entry.candidate()?.tag != tag { return Err(Error::Invalid("unexpected release tag")); }
    let sums = entry.fetch(SUMS, 65536, cancel)?;
    let cms = entry.fetch(CMS, 65536, cancel)?;
    let index = entry.fetch(INDEX, MAX_MANIFEST, cancel)?;
    active(cancel)?;
    let plan = verify(tag, &sums, &cms, &index)?;
    entry.check(&plan)?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{INDEX_BYTES, SUM_BYTES, TAG};
    use serde_json::json;

    #[test]
    fn listing_skips_unusable_entries_and_binds_only_the_signed_archive() {
        let plan = crate::manifest::signed_plan(TAG, SUM_BYTES, INDEX_BYTES).unwrap();
        let mut valid = json!({"tag_name":TAG, "draft":false, "prerelease":false, "assets": [
            {"name":SUMS, "state":"uploaded", "size":123}, {"name":CMS, "state":"uploaded", "size":456},
            {"name":INDEX, "state":"uploaded", "size":INDEX_BYTES.len()},
            {"name":plan.filename(), "state":"uploaded", "size":plan.bytes()}]});
        let mut draft = valid.clone();
        draft["draft"] = json!(true);
        let mut mismatched = valid.clone();
        mismatched["assets"][3]["size"] = json!(42);
        let entry: Entry = serde_json::from_value(mismatched).unwrap();
        assert!(entry.check(&plan).is_err());
        let mut partial = valid.clone();
        partial["assets"][1]["state"] = json!("new");
        let mut duplicate = valid.clone();
        duplicate["assets"].as_array_mut().unwrap().push(valid["assets"][0].clone());
        let cancel = AtomicBool::new(false);
        let mut page = vec![draft, partial, duplicate, valid.clone(), valid.clone()];
        valid["tag_name"] = json!("mengine-v2/../../evil");
        page.push(valid);
        let result = list(&cancel, |_| Ok(serde_json::to_vec(&page).unwrap())).unwrap();
        assert_eq!(result, [Release { tag: TAG.into(), version: "2.0.0-alpha.0".into(), prerelease: true }]);
        assert!(list(&AtomicBool::new(true), |_| panic!("request after cancellation")).is_err());
        assert!(list(&cancel, |_| Ok(b"{}".to_vec())).is_err());
    }
}
