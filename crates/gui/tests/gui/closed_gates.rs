//! The list of everything that's still closed.

use crate::*;

const OPEN: &str = "Closed Gates (Q)";
const EXPENSIVE: &str = "Gate [0,0] -> [1,0]";
const EXPENSIVE_OTHER_SIDE: &str = "Gate [1,0] -> [0,0]";
const CHEAP: &str = "Gate [0,0] -> [0,1]";
const ONLY_OWNER: &str = "Only the owner of this sector may open it";

/// There's a closed gate between the left and the right sector, and a cheaper one that leads to somewhere unknown.
fn create_universe() -> App {
    create_app_with(
        |_| {},
        |universe, _| {
            universe.sectors.add(RIGHT_SECTOR);
            let goods = [(SILICA_ITEM_ID, 20), (WAFER_ITEM_ID, 5)];
            let gate_pairs = &mut universe.gate_pairs;
            gate_pairs.add_closed(left(300.0, 0.0), right(-300.0, 0.0), goods);
            let leads_to = Hex::new(0, 1);
            universe.unexplored_gates.push(UnexploredGateSaveData {
                gate: closed_gate(
                    PersistentGateId::next(),
                    left(0.0, 300.0),
                    [(SILICA_ITEM_ID, 10)],
                ),
                leads_to,
                leads_to_name: "[0,1]".into(),
                leads_to_position: leads_to.into(),
            });
        },
    )
}

fn open(app: &mut App) {
    run_ticks(app, 5);
    click(app, OPEN);
}

/// From top to bottom.
fn listed_gates(app: &App) -> Vec<&'static str> {
    let gates = [CHEAP, EXPENSIVE, EXPENSIVE_OTHER_SIDE];
    let gates = gates.into_iter();
    let mut gates: Vec<_> = gates
        .filter(|x| is_visible(app, x))
        .map(|x| (find_text(app, x).top(), x))
        .collect();
    gates.sort_by(|a, b| a.0.total_cmp(&b.0));
    gates.into_iter().map(|(_, x)| x).collect()
}

/// Clicks on something that every gate in the list has.
fn click_below(app: &mut App, gate: &str, text: &str) {
    let top = find_text(app, gate).top();
    let position = find_all(app, text).into_iter().find(|x| x.top() > top);
    click_at(app, position.unwrap().center());
}

fn gate_id(app: &mut App, name: &str) -> PersistentGateId {
    let gate = find_by_name(app, name);
    get::<Gate>(app, gate).id()
}

#[test]
fn all_closed_gates_are_listed() {
    let mut app = create_universe();
    open(&mut app);
    // The cheapest one comes first
    assert_eq!(
        vec![CHEAP, EXPENSIVE, EXPENSIVE_OTHER_SIDE],
        listed_gates(&app)
    );
    for (text, amount) in [
        ("0/10", 1),
        ("0/20", 2),
        ("0/5", 2),
        ("Already explored", 2),
    ] {
        assert_eq!(amount, find_all(&app, text).len(), "{text}");
    }
    let hints = ["Dark and quiet", "Lots of rocks", "Something bright"];
    let hints = hints.iter().filter(|x| is_visible(&app, x));
    assert_eq!(1, hints.count());

    let gate = find_by_name(&mut app, EXPENSIVE);
    app.world_mut().entity_mut(gate).remove::<ClosedGate>();
    run_ticks(&mut app, 2);
    assert_eq!(vec![CHEAP, EXPENSIVE_OTHER_SIDE], listed_gates(&app));
}

#[test]
fn gates_can_be_opened_as_soon_as_everything_is_there() {
    let mut app = create_universe();
    open(&mut app);
    click_below(&mut app, EXPENSIVE, "Open Gate");
    assert!(take_commands(&mut app).is_empty());
    assert!(!is_visible(&app, "ready to open"));

    let gate = find_by_name(&mut app, EXPENSIVE);
    give(&mut app, gate, SILICA_ITEM_ID, 20);
    give(&mut app, gate, WAFER_ITEM_ID, 5);
    run_ticks(&mut app, 2);
    assert!(is_visible(&app, "1 ready to open"));
    assert_eq!(
        vec![EXPENSIVE, CHEAP, EXPENSIVE_OTHER_SIDE],
        listed_gates(&app)
    );
    click_below(&mut app, EXPENSIVE, "Open Gate");
    let gate = gate_id(&mut app, EXPENSIVE);
    let expected = vec![PlayerCommand::OpenGate { gate }];
    assert_eq!(expected, take_commands(&mut app));
}

#[test]
fn players_decide_whether_their_traders_supply_a_gate() {
    let mut app = create_universe();
    open(&mut app);
    let before = listed_gates(&app);
    click_below(&mut app, EXPENSIVE, SUPPLY_BOX);
    let gate = gate_id(&mut app, EXPENSIVE);
    let expected = PlayerCommand::SupplyGate {
        gate,
        is_enabled: true,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert_eq!(before, listed_gates(&app));
    let gate = find_by_name(&mut app, EXPENSIVE);
    assert!(app.world().get::<EntityIsSelected>(gate).is_none());
}

#[test]
fn a_click_on_a_gate_selects_it() {
    let mut app = create_universe();
    open(&mut app);
    click(&mut app, CHEAP);
    let gate = find_by_name(&mut app, CHEAP);
    assert!(app.world().get::<EntityIsSelected>(gate).is_some());
    assert!(is_visible(&app, "Required Goods"));
}

#[test]
fn gates_of_others_come_last() {
    let mut app = create_universe();
    let their_station = find_by_name(&mut app, "Their Station");
    let faction_id = get::<Owner>(&app, their_station).faction_id;
    let sector = find_sector(&mut app, LEFT_SECTOR);
    (app.world_mut().entity_mut(sector)).insert(Owner { faction_id });
    open(&mut app);
    assert_eq!(
        vec![EXPENSIVE_OTHER_SIDE, CHEAP, EXPENSIVE],
        listed_gates(&app)
    );
    assert_eq!(2, find_all(&app, ONLY_OWNER).len());
    for text in [SUPPLY_BOX, "Open Gate"] {
        assert_eq!(1, find_all(&app, text).len(), "{text}");
    }
}

/// All of them are at the right side of the screen.
#[test]
fn only_one_of_the_windows_is_open() {
    let mut app = create_universe();
    run_ticks(&mut app, 5);
    let windows = [
        ("Fleets (G)", "New Fleet"),
        ("Supply and Demand (E)", "Universe"),
        (OPEN, CHEAP),
    ];
    for index in [0, 1, 2, 0, 2, 1, 0] {
        click(&mut app, windows[index].0);
        for (i, (_, content)) in windows.iter().enumerate() {
            assert_eq!(i == index, is_visible(&app, content), "{content}");
        }
    }
    click(&mut app, windows[0].0);
    assert!(windows.iter().all(|(_, x)| !is_visible(&app, x)));
}
