//! Hardcoded quest display database (mirrors `legacy-typescript/src/config/questDb.ts`).
//! Used as a fallback for quest names when API metadata is missing.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Known quests: id → human-readable name. `duration` fields from the
/// original DB are not needed by the Rust port (the API `target` value is
/// authoritative), so only the name is preserved.
static DB: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    [
        ("1432436088508780675", "R.E.P.O. Monster"),
        ("1436125144404725770", "Download Comet Browser"),
        ("1439764528715010058", "New Season Ahsarah"),
        ("1440059727005614090", "Opera GX"),
        ("1418350811687419914", "The Power of Nitro"),
        ("1425677992721514516", "Battlefield 6 Launch"),
        ("1432424574561026070", "Dance with a Demon"),
        ("1435391191834165398", "ABI Red Drops Fest"),
        ("1437518140476100638", "Marvel Rivals S5.0"),
        ("1431027486506094623", "Amazon Luna"),
        ("1428083229587669155", "Bloons TD 6 Dart Monkey"),
        ("1428459919212019874", "Crimson Desert"),
        ("1435016951251603496", "Courtroom Chaos"),
        ("1421275302923079721", "Space Marine 2 Free Demo"),
        ("1435012985872715946", "Anno 117"),
        ("1432205768106705070", "Battlefield REDSEC"),
        ("1435367355759726642", "King of Meat Sale"),
        ("1436481141711442101", "Where Winds Meet Launch"),
        ("1430279721777762495", "PvZ Replanted"),
        ("1432798014786764871", "Honkai: Star Rail"),
        ("1410358070831480904", "Mobile Orbs Intro"),
        ("1428139680477614150", "ARC Raiders"),
        ("1432410015721062480", "ARC Raiders"),
        ("1427820398283722833", "Painkiller"),
        ("1427811805065121875", "Battlefield 6 on PS5 Video"),
        ("1435777559475257428", "Amazon"),
        ("1422714633357103315", "Monopoly at McD's"),
        ("1435324548827451605", "GO Wild Area 2025"),
        ("1437537235133005914", "Call of Duty: Black Ops 7"),
        ("1438202046804136028", "Microsoft Edge - Your AI Browser"),
        ("1428092429030129755", "Chainsaw Man – The Movie: Reze Arc"),
        ("1434969640194539610", "Dinkum on Switch"),
        ("1438642430571315290", "Alloyed Collective Gupdoption"),
        ("1433219183411462265", "Palworld Collab"),
        ("1435003145339273317", "The Running Man"),
        ("1433542422268350574", "Firefox"),
        ("1430258734113755247", "Jurassic World Rebirth"),
        ("1432770475590684784", "Fortnite Discord"),
        ("1438303745166409840", "EVE Online Video"),
        ("1425291943302398073", "Discord Halloween 2025"),
        ("1427829905323724922", "Bugonia"),
    ]
    .into_iter()
    .collect()
});

/// Look up a quest name in the database; returns `None` if unknown.
pub fn quest_name(id: &str) -> Option<&'static str> {
    DB.get(id).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_quest_resolves() {
        assert_eq!(quest_name("1440059727005614090"), Some("Opera GX"));
        assert_eq!(quest_name("1418350811687419914"), Some("The Power of Nitro"));
    }

    #[test]
    fn unknown_quest_is_none() {
        assert_eq!(quest_name("0000000000000000000"), None);
    }
}
