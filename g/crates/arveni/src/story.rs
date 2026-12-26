//! Follows everything light through the film: who wears it, who holds it, and what can't happen.
use crate::check::{Check, From};
use crate::library;
use crate::model::{Act, Event, How, Place};
use crate::parse::Line;
use crate::report::{quote, Span};

/// One moment of the story, in the order it happens
pub enum Step {
    Do(Event),
    /// Something here couldn't be read, so this thing, or any, may be elsewhere now
    Doubt { t: f64, what: Option<String> },
}
impl Step { pub fn t(&self) -> f64 { match self { Step::Do(e) => e.t, Step::Doubt { t, .. } => *t } } }

#[derive(Clone, PartialEq)]
enum Where { Worn(String), Held(String), Loose, /** never complain about this one */ Unsure }

pub fn follow(c: &Check, place: &Place, steps: &[(&Line, Step)]) {
    let from = |name: &str| c.known(name).map(|k| &k.from);
    // Things whose own line had a mistake aren't in the place, so nothing is known about them
    let mut things: Vec<(String, Where)> = c.things.iter().filter(|k| c.is_loose(&k.from)).map(|k| {
        let start = match place.things.iter().find(|t| t.name == k.name).map(|t| &t.at) {
            Some(Some((How::On, on))) if from(on).is_some_and(|f| c.is_creature(f)) => Where::Worn(on.clone()),
            Some(_) => Where::Loose,
            None => Where::Unsure,
        };
        (k.name.clone(), start)
    }).collect();
    let catches = |name: &str| from(name).is_some_and(|f| *f != From::Unknown && c.can(f).0.contains(&"catches"));
    // A line can come up several times, so remember the ones where something lifts
    let lifting: Vec<*const Line> = steps.iter().filter(|(_, s)| matches!(s, Step::Do(Event { act: Act::Lift, .. }))).map(|(l, _)| *l as *const Line).collect();

    for (line, step) in steps {
        let event = match step {
            Step::Do(e) => e,
            Step::Doubt { what, .. } => { for (name, h) in &mut things { if what.as_ref().is_none_or(|x| x == name) { *h = Where::Unsure; } } continue; }
        };
        let who = &event.who;
        let name = match &event.act {
            Act::Lift | Act::Tumble => who,
            Act::Chase { target } | Act::Catch { target } | Act::Wear { target } | Act::Give { target, .. } => target,
            _ => continue,
        };
        let Some(i) = things.iter().position(|(n, _)| n == name) else { continue };
        let now = things[i].1.clone();
        let (me, it) = (quote(who), quote(name));
        let wears = |head: &str| things.iter().find(|(n, h)| n != name && *h == Where::Worn(head.into())).map(|(n, _)| quote(n));
        let has = match &now { Where::Worn(x) => format!("{} is wearing it", quote(x)), Where::Held(x) => format!("{} is holding it", quote(x)), _ => "it is loose".into() };
        let loose = matches!(now, Where::Loose | Where::Unsure);
        // What to say when it can't happen, or where it is afterwards
        let after = match &event.act {
            Act::Lift => Ok(Where::Loose),
            Act::Tumble if loose || lifting.contains(&(*line as *const Line)) => Ok(Where::Loose),
            Act::Tumble => {
                c.fix(line, &[(Span::at(line.clauses[0][0].span.from), "lifts off, ")], format!("{it} can't tumble yet, because {has}. It lifts off first."));
                continue;
            }
            Act::Chase { .. } if loose => Ok(now),
            Act::Catch { .. } if loose => Ok(Where::Held(who.clone())),
            Act::Chase { .. } | Act::Catch { .. } => {
                let verb = if matches!(event.act, Act::Chase { .. }) { "chase" } else { "catch" };
                Err(format!("{me} can't {verb} {it}, because it isn't loose: {has}. Let the wind take it earlier, for example: {it}: lifts off, tumbles downwind"))
            }
            Act::Wear { .. } => match (&now, wears(who)) {
                (Where::Worn(x), _) if x == who => Err(format!("{me} is already wearing {it}. Take out \"wears {it}\".")),
                (Where::Held(x), Some(other)) if x == who => Err(format!("{me} can't put on {it}, because {me} is already wearing {other}, and a head holds one thing.")),
                (Where::Unsure, _) => Ok(Where::Worn(who.clone())),
                (Where::Held(x), None) if x == who => Ok(Where::Worn(who.clone())),
                (Where::Loose, _) => Err(format!("{me} can't put on {it}, because it is loose. {}", if catches(who) { format!("{me} has to hold it first, for example: {me}: catches {it}") } else {
                    // Without arms, it can only be a gift
                    match c.things.iter().find(|k| catches(&k.name)).map(|k| quote(&k.name)) {
                        Some(x) => format!("Somebody has to catch it for {me}, for example: {x}: leaps, catches {it} and later {x}: gives {it} to {me}"),
                        None => format!("Somebody with arms can catch it and give it to {me}, but there is nobody like that in this place. For example: {}", library::example(false)),
                    }
                })),
                (Where::Worn(x) | Where::Held(x), _) => Err(format!("{me} can't put on {it}, because {has}. {0} can hand it over, and then {me} wears it right away: {0}: gives {it} to {me}", quote(x))),
            },
            Act::Give { to, .. } => {
                let mine = match &now { Where::Worn(x) | Where::Held(x) => x == who, Where::Loose => false, Where::Unsure => true };
                if to == who { Err(format!("{me} can't give {it} to itself. Name someone else after \"to\".")) }
                else if !mine { Err(format!("{me} doesn't have {it} to give: {has}.{}", if now == Where::Loose { format!(" First: {me}: catches {it}") } else { String::new() })) }
                else if let Some(other) = wears(to) { Err(format!("{0} can't take {it}, because {0} is already wearing {other}, and a head holds one thing. Let {other} lift off first.", quote(to))) }
                else { Ok(Where::Worn(to.clone())) }
            }
            _ => continue,
        };
        match after { Ok(h) => things[i].1 = h, Err(message) => c.say(line, message) }
    }
}
