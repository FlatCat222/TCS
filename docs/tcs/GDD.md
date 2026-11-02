# The Cursed Sea (TCS) — Game Design Document

> **Status:** Pre-production (design direction set; engine built through Phase 2; the first systems, the first enemy, the weapons, the cameras, and Jerry are playable on the greybox, with a limited color depth and colored light; the lighting pass is under way, with the ship's light baked and drawn)  
> **Version:** 1.2  
> **Format:** Markdown  
> **Genre:** Strategy / Survival / Light Horror / Simulation  
> **Perspective:** First-person  
> **Presentation:** Retro low-poly 3D at low resolution (early Doom + Vampire Survivors stylization)  
> **Core idea:** Operate a strange cargo ship across the Cursed Sea, deliver shipments, maintain the vessel, and deal with skeletons, storms, and Jerry—the fire dragon.  
> **Shorthand:** TCS

### Revision History

| Version | Summary |
|---|---|
| 0.1 | Initial concept: premise, pillars, systems, creatures, tone, progression. |
| 0.2 | Added presentation direction (retro low-poly), ship layout and ship motion as a core system, VHS-style cameras, voyage length, comfort options, platform and scope notes. Replaced the "custom engine" section with technology direction (a reusable engine built alongside the game). Replaced the prototype section with a phased development plan. Updated open questions. |
| 0.3 | Removed money, economy, and ship upgrades. Progression is now endless deliveries of rising difficulty (more dangerous routes, an aging ship, more enemies); a failed delivery is retried. Added the pre-rendered intro and arrival videos, and the rule that no land is ever visible. Added atmosphere direction (dark, open distance, variable fog, storms visible on the horizon, dark spruce ship). Added the Raspberry Pi Zero stress target, live 30 Hz tick fallback, low-end fallbacks, and a host-authoritative architecture for possible future co-op. Gameplay happens only at night, at sea. Updated open questions. |
| 0.4 | Added the night sky: stars on clear nights that twinkle subtly, hidden by haze and storms; the sky is lighter at the horizon and darkest overhead. Weather now also sets sky haze and how many stars show. The sea is mostly dark, catching moonlight only on wave faces turned toward the moon. |
| 0.5 | Fog is its own weather condition, independent of storms: a calm night can be foggy and a rough one clear. Added meteor showers: an occasional sky event on clear nights. The greybox confirmed the walking pace (bridge to boiler room is about 16 seconds at a walk). Noted hatch covers for later, so dropping through a hatch is not a free shortcut. |
| 0.6 | Recorded the greybox feel test (all four questions answered). Added blocky clouds with depth (thicker in the middle) as a planned sky feature. Listed sky and weather extras (independent fog, clouds, meteor showers) and hatch covers in the milestone plan. The sea never shows inside the ship. |
| 0.7 | Added the night clock (dusk to dawn, read on the bridge clock, ship's bell every hour) and arrival by voyage progress: the clock follows the ship, so dawn always comes on arrival; mistakes slow the ship and the clock, making the night longer in real time (about a minute). Interaction prompts ("HOLD E TO ..."), naming the button on the device in use, with a progress bar. Added pacing: the enemies are the heart of the night, with only about 10% of it quiet (5% if 10% feels slow); a director schedules threats by phase of the night; chores (COMPASS™ calibration, cargo lashings, the boiler) add pressure by competing with threats, never as busywork. The boiler stays minor: 2 or 3 problems per voyage. |
| 0.8 | Decisions from playing milestones 1 and 2 (D-078 to D-081). The delivery report on arrival, then sailing again: the next delivery, or the same night again after a failure. The first skeleton goes for the cargo, swings at anyone who gets close (a wind-up of 0.4 to 0.7 s), and never chases. Health with no number: three hits black the player out where they fall for a counted-down 30 seconds, then a few seconds' grace. Both weapons, a pouch refilled at a locker on the bridge, and holstering (work needs free hands). The COMPASS™ holds true for a while after calibrating and has a warning lamp. Each crate's lashing wears at its own pace. Pacing: an interim 40% quiet with skeletons alone. Melee weapons and more enemy types noted as future ideas. |
| 0.9 | Designed the cameras (Wayne, 2026-10-12): a station on the electrical deck, a battery charged by the boiler (about 2 minutes of viewing), a 3-second boot, a fullscreen feed, static on flipping and as the battery runs down, four auto-panning cameras (deck, cargo hold, boiler room, and a fixed top-down view from the mast), and electrical damage repaired by hand (a wrench later). The final ship has 3 full decks plus the quarterdeck. Built and played (milestone 3 closed 2026-10-14): flip static clears in 1 second, the battery lasts 2 minutes and recharges in about 2.7, a skeleton sometimes goes for the electrical panel and an ignored boiler that vents trips the electrics, and a feed cut that way shows "NO SIGNAL". |
| 1.0 | Designed Jerry (Wayne, 2026-10-17; section 9). He doesn't seek out light, but a lit ship can be seen from far off, a dark one only up close, and a gunshot gives the ship away for a moment. A hidden suspicion builds slowly while he can see the ship (time to reach the lights, not time to relax) and shows only in what he does. If he sees the ship he breathes fire along it: everything breaks (the electrics, cargo lashings, the COMPASS™), anyone on deck blacks out briefly, and a fire starts that spreads and destroys what it reaches until it is put out with an extinguisher from the boiler room. It is harsh because it can be avoided, and never the end of a delivery if handled well. There is no moon: starlight shows shapes only, so the ship's lights matter (one switch on the bridge for now). Milestone 4 is split into 4a (Jerry and the lights) and 4b (fire and the extinguisher). Melee noted for later: quiet, but 3 to 5 hits per skeleton. |
| 1.1 | Decisions from playing milestone 4a (Wayne, 2026-10-17 to 2026-11-01; D-099 to D-105). The look moves to a limited color depth so light can have color (cold starlight, warm lamps, fire); color depth is part of the look, never a setting. The dark is darker: with the lights out the player goes off almost nothing, the ship a near-black shape against the sky. Jerry's glow lights up the sky and the fogged sea around him, centered on him. **Jerry passes by** in a straight line, near or far, and never circles: circling would mean he had seen the ship. 4a closed 2026-11-01. The lighting pass (milestone 5) bakes light for every setting (live lights only for the fire, since live light without shadows would see more in the dark), lights creatures from a grid of baked light, and gives the ship two switches: the bridge's (the deck lanterns, the bridge, the cabin) and one below deck, whose lights show less from outside. Fire (4b) comes after the lighting, with heavy smoke. |
| 1.2 | Wayne's playtest of the lighting pass (2026-11-02, D-113). The lights-out risk stays as it is: the player chose to put the lights out, so the dark feels like care, not frustration. The quiet target moves to 20 to 30% (from 10%). Hatches to the lower decks, opened and closed, are where leaving the lights below on will get a cost, and a place to tune pacing. Crates are paced well (the stand-in crew is slower than a player). |

---

## 1. High Concept

**The Cursed Sea** is a strategy-focused first-person game about operating a cargo ship across a dangerous, supernatural sea.

The player is a single crew member responsible for an entire shipment. Each journey generally takes one night. The player must keep the ship operating, protect the cargo, manage resources, react to weather, and deal with supernatural problems.

The nights never end. Each delivery is harder than the last, and the only goal is to keep delivering.

The game takes inspiration from the **gameplay structure** of games such as FNAF—monitoring threats, managing limited attention/resources, and surviving a dangerous period—but is **not a FNAF fan game**.

The ship is not historically accurate. It looks like an old movie-style wooden pirate ship, but it has whatever technology and equipment make the gameplay fun: cameras, autopilot, electrical systems, and other modern conveniences can coexist with boilers, lanterns, candles, flintlocks, and muskets.

The world does not treat this technological mismatch as a mystery.

It is simply how the world works.

The game is presented as a **deliberately retro, low-poly, low-resolution 3D game**. That look is a stylistic choice, not a limitation (see section 18).

---

## 2. Design Pillars

### 2.1 Strategy Comes First

The primary experience should be making decisions.

The player should constantly consider:

- What needs attention right now?
- What can wait?
- How much time do I have?
- Is the cargo safe?
- Can the ship keep operating?
- Should I leave the bridge?
- Is the weather getting worse?
- Is that skeleton actually a threat?
- Where is Jerry?
- Can I afford to spend ammunition or supplies?

The game should not primarily be about being scared.

### 2.2 Horror Through Circumstances

The game contains horror elements, but is **not primarily a horror game**.

Fear should emerge naturally from:

- Darkness
- Fog
- Storms
- Isolation
- Skeletons
- Jerry
- Strange sounds
- Limited information
- Being alone on a large ship

The player should occasionally feel genuine tension without the game constantly trying to scare them.

### 2.3 Slightly Funny, Not a Comedy

The world contains absurd situations, but characters generally treat them as normal.

Examples:

- A skeleton knocks on a lower-deck door.
- A skeleton climbs aboard and then seemingly doesn't know what to do.
- Everyone casually discusses the fire dragon.
- A compass company somehow requires periodic updates.
- Nobody knows why skeletons can appear under the ocean.

The humor should be **deadpan and occasional**.

### 2.4 The Ship Is the Main Gameplay Space

The ship should feel like a machine the player operates.

The player can walk around it and physically deal with:

- Cargo
- Boiler problems
- Engine systems
- Lighting
- Weapons
- Cameras
- Doors
- Controls
- Repairs

The ship is not merely a setting.

It is the player's primary tool and responsibility. It is a **real, continuous, multi-deck space**, and it moves with the sea (see sections 6.6 and 6.7).

---

## 3. Setting

The player operates a cargo ship crossing the **Cursed Sea**.

The ship looks like a traditional wooden pirate ship from popular movies, despite having technology from a mixture of eras.

The player is **not a pirate**.

They are simply a crew member doing a cargo transportation job.

### Why Travel at Night?

The ship operates at night because it would overheat during the day.

This is treated as a practical fact rather than a major mystery.

**Gameplay only ever happens at night, at sea.** There is no daytime gameplay; daylight and the shore appear only in the pre-rendered videos.

---

## 4. The Player

The player is a single crew member.

They are responsible for the entire night voyage.

Their job is to:

1. Set off from shore with a shipment.
2. Operate the ship.
3. Maintain the ship.
4. Protect the cargo.
5. Cross the Cursed Sea.
6. Deal with threats and environmental problems.
7. Deliver enough of the shipment intact.
8. Continue to the next, harder delivery.

The player is not an elite soldier, pirate, or supernatural hunter.

They are essentially a worker who has been given an unusually dangerous job.

**Health** (0.8): there is no health number. A skeleton's hit flashes a red border around the screen; a thin red border stays while one more hit would black the player out. The third hit blacks them out where they fall: the screen goes dark with a countdown ("30 S") while the night goes on without them, and the skeletons have the ship to themselves. They come to where they fell, and the skeletons leave them alone for a few seconds. A hit heals after a while without another.

---

## 5. Core Gameplay Loop

```text
Intro video: setting off from shore (pre-rendered)
      ↓
Out at sea (no land in sight)
      ↓
Set Course / Autopilot
      ↓
Monitor Ship
      ↓
Maintain Systems
      ↓
Respond to Threats
      ↓
Manage Weather / Sea Conditions
      ↓
Protect Cargo
      ↓
Arrival video (pre-rendered)
      ↓
Delivery report: packages intact vs. packages required
      ↓
Passed → next delivery (harder)   |   Failed → retry the same delivery
```

The player should be balancing several systems simultaneously rather than completing a linear sequence of tasks.

**No land is ever visible during play.** The shore appears only in the intro video, and the destination only in the arrival video. Out at sea, there is only the sea.

### 5.1 Voyage Length

A typical voyage is intended to last about **14 to 18 minutes** of real time.

This is a working target, not a fixed rule. The length is a tunable value, to be adjusted once a full voyage can be played. Event spacing, the night clock, and pacing all derive from it.

Every delivery is the same length of night; difficulty never comes from making nights longer. **The only thing that lengthens a voyage is the player's own mistakes** (section 5.3): a ship that is off course or short of steam arrives late, by up to about a minute. A minute more in rough seas is a real cost.

### 5.2 Endless Deliveries

The game is a sequence of deliveries that never ends, like nights in FNaF that keep going and keep getting harder.

- **Passing a delivery:** arrive with at least the required number of packages intact. The required number is shown before setting off.
- **Failing a delivery:** arriving with too few intact packages means retrying the same delivery. Progress is never lost; difficulty only rises after a success.
- **What stays the same:** the ship, the kinds of threats, and the length of the night.
- **What changes:** each delivery is different, and harder, for three reasons:
  1. **More dangerous routes:** worse weather, rougher seas, more hazardous waters.
  2. **An aging ship:** the same ship gets older each delivery, so systems break down more often.
  3. **More enemies:** more skeletons, and more frequent supernatural trouble.

### 5.3 The Night Clock

Each voyage runs from **dusk (8 PM) to dawn (6 AM)** of in-game time, spread over the voyage length: at 16 minutes, one in-game hour is about 96 seconds. Times and lengths are tunable.

- **The clock follows the ship, not real time.** The ship covers the route as it sails, and the clock shows how far through the night it is. Sailing off course (an uncalibrated COMPASS™, section 12) or slowly (boiler trouble, section 6.1) slows the ship, and the clock slows with it, while everything else (the sea, the creatures, the player) carries on at normal speed. So **dawn always comes on arrival**, never at 10 AM in the dark; a slow ship simply makes a longer night in real time. Progress never stops completely, so a voyage runs at most around a minute or two long, and the night's threats keep coming until dawn.
- **Reading the time is time management.** The time is shown in the world, not on a HUD: a clock on the bridge, which the player has to walk to.
- **The ship's bell** rings once every in-game hour, so the player keeps a rough sense of the time anywhere on the ship. (More often would get annoying at this pace.)

### 5.4 Pacing: Something Is Always Happening

The enemies are the heart of the night. **Threats (skeletons, Jerry, storms, and the creatures still to come) should keep the player busy for most of the voyage**, with only about **20 to 30% of the night quiet** (Wayne's playtests, 1.2; it may move as the game is iterated on; the first aim was 10%). The game should never feel like it is handing out busywork to fill the time.

**For now** (0.8): with skeletons as the only threat, the target is about **40% quiet**; Jerry, storms, and the camera will fill most of the rest, and then the target moves toward 20 to 30%. Skeletons arrive spread through each phase (the most in the witching hours), never bunched, and the first comes soon after dusk, so every night opens with a visitor (D-114). With the cameras in (0.9), the measured quiet is unchanged: the cameras are a tool the player spends time on by choice, not a threat, and their electrics add one chore. With Jerry in (1.1), a crew that reacts to him in time still has about 39% of the night quiet (D-098, D-103), since no skeletons come while he is about. The next target, on the way to 20 to 30%, is still to be set; storms and the fire (4b) are expected to fill most of the gap.

**A director, not a script.** The night has phases that set how much happens:

| In-game time | Phase | Feel |
|---|---|---|
| 8 to 10 PM | Dusk | Threats start; short quiet stretches |
| 10 PM to 1 AM | Early night | Threats begin to overlap |
| 1 to 4 AM | Witching hours | The peak |
| 4 AM to arrival | Before dawn | One last push |

Within each phase, events are scheduled from the voyage's seed with minimum and maximum gaps, so every night is different but fair. The director keeps the quiet time near its target and deliberately lets some events coincide, to make decisions like *the boiler pressure is climbing, but a skeleton is on the hull: go below now, or deal with the skeleton first?*

**Chores are pressure, not filler.** They are small jobs that can be put off, but not forever. They matter because they compete with the threats for the player's time and pull the player across the ship, away from where the threat is:

- **COMPASS™ calibration** (bridge): the course slowly drifts; calibrating corrects it (section 12).
- **Cargo lashings** (hold): rough seas loosen the straps; a loose crate can shift and break (section 6.5).
- **The boiler** (boiler room): 2 or 3 problems per voyage (section 6.1).
- **The electrics** (the cabin under the quarterdeck, 0.9): after a skeleton smashes the panel or the boiler vents, no cameras until repaired (section 6.3).

Later chores, with the systems they belong to: putting out fires (with Jerry, milestone 4b), relighting lanterns (with the lighting pass), and pumping the bilge (with storms).

---

## 6. Ship Systems

### 6.1 Boiler

The boiler powers the ship.

It can develop minor problems such as leaks.

A boiler issue should generally be a small gameplay interruption rather than a full engineering simulator.

Examples:

- Steam leak
- Pressure problem
- Temperature problem
- Valve issue
- Cooling problem

The player may need to leave their current position, repair the problem, and return to their previous task.

**How often:** about **2 or 3 problems per voyage**, placed by the director (section 5.4), sometimes at awkward moments on purpose. The boiler is a minor part of the game: something to keep the player busy and force a decision, not a system to master.

**If ignored:** the boiler loses steam and the ship slows, so the voyage runs late (section 5.3), and a slow ship is easier prey for everything else.

---

### 6.2 Autopilot

The ship has an autopilot system.

The player can use it to maintain a course while they perform other tasks.

Autopilot should make the ship easier to operate, but not remove the need for the player to manage the voyage.

Potential situations:

- Normal cruising
- Bad weather
- Course adjustments
- Manual override
- Unexpected obstacles

---

### 6.3 Cameras

The ship has cameras despite its otherwise old-fashioned appearance.

Cameras provide information about areas the player is not currently occupying. They give the player a better picture of what is going on across the ship, so they can choose where to go (and skip the trips they don't need). They support strategy rather than copying FNAF's camera system.

#### The Camera Station (0.9)

- **Where:** a station on the **electrical deck** (deck 2 of the final ship: electrical equipment, ammunition, and the cameras; section 6.6). On the placeholder ship it is the cabin under the quarterdeck.
- **Powering up:** the player switches the system on at the station. It takes about **3 seconds** to boot, then the view goes **fullscreen** to the feed.
- **Flipping:** the player flips between cameras. Each flip starts in heavy static that clears to the normal amount over about **1 second** (2 felt too long in play).
- **Leaving:** stepping away from the feed powers the system down. Checking the cameras again costs another boot.
- **The player can't see their own room while watching.** A skeleton can walk in on them; a hit throws the player out of the feed (and powers it down).

#### Power

- The cameras run on a **battery charged by the boiler** over time. A full battery gives about **2 minutes** of viewing, and it recharges from empty in about 2.7 minutes (Wayne, 0.9: shortened from 3 and 4 minutes, keeping the same ratio).
- As the battery runs low, **more and more static** creeps in, until the system shuts off.
- After running flat, it won't boot again until the battery is back to about **25 to 30%**.
- How fast it recharges is tuned by feel. A boiler in trouble charges it slowly or not at all, so an ignored boiler costs the cameras as well as speed.

#### The Cameras

| Camera | Where | Movement |
|---|---|---|
| Deck | At the bow, looking aft along the main deck | Auto-pans between the port and starboard rails |
| Cargo hold | In the hold, over the crates | Auto-pans |
| Boiler room | In the boiler room | Auto-pans |
| Mast | High on the mast, looking down on the deck (top-down, still a 3D view) | Fixed |

**Auto-panning** works like a fan turning: about **3 seconds** to sweep from one side to the other, then a pause of about **1.5 to 2 seconds** at each end (a baseline, tuned by feel). The player doesn't control it, on purpose: a skeleton can come over the rail while the camera is looking the other way. Missing something because the camera was turned away is the price of a cheap camera, not an unfair degradation.

The engine room and the hull sides are not covered for now; the set may change with the final ship.

#### Damage and Repair

The **electrical system** can be damaged (0.9):

- **By skeletons:** a skeleton done dawdling on deck sometimes (about one in four) heads for the electrical panel in the cabin instead of the cargo, and smashes it.
- **By the boiler:** when an ignored boiler problem reaches the red line and the safety valve vents, the surge trips the electrics. Fixing the boiler in time protects the cameras too.
- **By storms**, later (section 10).

Damaged electrics stop the cameras and the battery's charging until they are repaired at the panel ("HOLD E TO REPAIR THE ELECTRICS", about 4 seconds, free hands; section 18.4). A warning lamp blinks on the panel meanwhile. If the electrics go while the player is watching, the feed cuts to a "NO SIGNAL" card for a second, then powers down: unlike a flat battery, it doesn't fade, so the player knows something broke.

**Later:** a **wrench** the player equips for electrical repairs (and perhaps for tightening cargo lashings). Not built yet.

#### VHS-Style Feeds

Camera feeds look like **old video recordings**: a lower frame rate, static, tracking lines, and color bleed, all in the game's palette and pixel size.

This is both a style choice and a gameplay mechanic. Because detail is hard to make out, the player has to decide whether a shape is a skeleton or just a barrel.

Possible gameplay hooks:

- Static increases during storms or when the boiler is under stress.
- A feed can cut out if a skeleton damages the camera.
- As the ship ages over the deliveries, feeds degrade and drop out more often.

**Fairness rule:** degraded feeds cost the player *detail*, never *information*. A threat's silhouette and motion should always remain readable, through the static after a flip and the static of a low battery alike. (The last few seconds before the battery dies are the exception: the player sees that coming.) To that end (0.9), most of the snow is dark, so a skeleton's pale bone stands out against it; heavy static is mostly rows shifting and a rolling tracking band, which cost detail but keep shapes and motion; and the camera's name, battery, and controls sit on dark boxes that stay readable over any static.

---

### 6.4 Lighting

The ship can contain a mixture of:

- Electric lights
- Lanterns
- Candles
- Other practical lighting

Lighting is a minor world/gameplay element rather than a central mystery.

Some situations may require lights to be turned off, particularly when dealing with Jerry. Turning lights off should be a clear, immediate, meaningful decision.

Lighting also serves readability: lantern glow, darkness, and Jerry's fire should all remain clearly distinguishable in the game's limited color depth (light has a few fixed colors: cold starlight, warm lamplight, fire; D-100).

#### The Lights (1.0)

- **There is no moon.** At night only starlight remains, and in starlight, as in real life, the player makes out shapes and little else: outlines against the sky, the rail, a figure moving. With the ship's lights off the decks are nearly black. That is the cost of hiding from Jerry, and the reason the lights exist: they are how the player sees skeletons, work, and the way around the ship.
- **Two switches** (milestone 5, D-105, D-106). Pressing one (not holding) flips its lights at once, so the effect is immediate and clear (section 18.2).
  - **The bridge switch,** by the bridge door: the lanterns along the deck rails, on the mast and quarterdeck, the bridge's own light, and the main light in the cabin under the quarterdeck. The bridge is where the player sees Jerry's glow, and the run there from below is part of the pressure.
  - **The switch below deck,** by the aft hatch ladder: the lights in the hold and the boiler room. They show less from outside: with only those on, Jerry's suspicion still falls, just a little more slowly than with the ship fully dark.
- **Light falls where it would** (D-109): each lamp lights what it can reach, and decks and walls cast shadows. Below deck only the hatches let in any starlight, so with the lights out the hold is near black.
- **The cameras** see by the same light: with the lights off, the feeds are nearly black too.

---

### 6.5 Cargo

Cargo is the reason the player is making the voyage.

Shipments can consist of different goods, such as:

- Medicine
- Supplies
- Equipment
- Other commercial goods

Cargo can potentially be:

- Damaged
- Lost
- Destroyed
- Successfully delivered

Delivering at least the required number of intact packages lets the player move on to the next delivery (see 5.2). There is no payment.

**Lashings:** cargo in the hold is strapped down. The ship's motion slowly loosens the straps, faster in rough seas. A loose crate can shift as the ship rolls and break what is inside. Re-tightening the lashings is a chore (section 5.4).

Each crate's lashing wears at its own pace (0.8), so crates go loose a few at a time through the night rather than all at once. Each crate has two straps: one comes off as the lashing wears (a warning), the second when it is loose. A loose crate gives the player some time before it breaks, but not forever.
---

### 6.6 Ship Layout and Movement

The ship is a single, continuous 3D space with real decks. Floors are actual floors; there is no fading or teleporting between levels.

**Target layout** (0.9): **3 full decks** plus the quarterdeck, connected by ladders and/or stairs:

| Deck | What is there |
|---|---|
| Quarterdeck | The helm and the COMPASS™ |
| 3 | The main deck (open; contents to be decided) |
| 2 | The electrical deck: electrical equipment, ammunition, and the camera station |
| 1 | The boiler, the cargo hold, and the rest of the ship's machinery |

The greybox ship is a placeholder with 2 decks plus the quarterdeck; its camera station is the cabin under the quarterdeck. The exact layout is still to be decided.

**Travel time is a strategic cost.** Walking between the bridge, the boiler room, and the cargo hold takes real time, so every trip away from a station is a decision ("Do I have time to run down there?").

Walk speed, run speed, and climb speed strongly shape the atmosphere of the game. They are **tuned by feel** on a simple playable ship rather than decided on paper, by timing key trips (for example, bridge to boiler room) and adjusting the ship's dimensions and speeds until the pacing feels right.

**Confirmed in the greybox (Phase 1):** the walking pace feels right as built: walking about 3 m/s, running about 5.5 m/s, ladders about 2.2 m/s, which makes the trip from the bridge down to the boiler room about 16 seconds at a walk. That is slower than the first paper estimate (about 8 seconds); the slower pace is the one that felt right.

**Hatches (later):** open hatches let the player drop straight to the deck below, faster than the ladder. Hatch covers (and what opening or closing them costs) will be added later, so dropping through is not a free shortcut.
Hatches that are opened and closed are also where leaving the lights below deck on gets a cost (Wayne, 1.2): today Jerry can't see those lights from afar, and nothing makes the player pay for them. How exactly (lights showing through open hatches, the time it takes to open and close them) is to be designed with the covers; it is also a good place to tune pacing if it is off.

---

### 6.7 Ship Motion (Sway)

Ship sway is a **vital part of the game**, not decoration.

The ship pitches, rolls, and heaves with the waves, and the player moves and tilts with it.

Effects of ship motion:

- The player's view tilts and shifts slightly with the deck.
- The player's footing is affected, especially in heavy seas.
- Large waves can cause stumbles.
- Weapon aim drifts while the deck moves.
- Loose objects, hanging lanterns, and cargo respond to the motion.
- Heavier weather makes everything harder: movement, repairs, and shooting.

Ship motion is driven by the sea state, and the sea state is driven by the weather (see section 10). Calm seas barely move the ship; storms make it genuinely difficult to operate.

All motion effects must be adjustable for comfort (see section 19).

---

## 7. Weapons

The player has weapons for dealing with skeletons.

### Flintlock

Potential characteristics:

- Shorter range
- Faster handling
- Limited ammunition
- Useful against nearby skeletons

### Musket

Potential characteristics:

- Longer range
- More powerful
- Slower handling/reload
- Useful against threats farther away

Weapon use should be strategic.

Ammunition should not be infinite or meaningless.

Aiming is affected by ship motion (see section 6.7).

### As Built (0.8)

- **The flintlock** reaches about 25 m and is quick to bring up and reload; **the musket** reaches about 60 m, is accurate, and is slow. One hit fells a skeleton (future, tougher enemies are what the musket's power is for; see section 24).
- **Ammunition:** each weapon holds one loaded shot; reloading takes a shot from a small pouch (6). A locker on the bridge refills the pouch from a limited stock for the night (18): restocking is a trip, and a decision.
- **Hands:** the night starts with the weapon put away. Working on things (calibrating, fixing, tightening, taking shot) needs free hands; the weapon is drawn and put away by a button.
- **Aim** drifts with the deck and the hands, shown by the gun and a small crosshair, and scaled by the comfort setting (section 19).

---

# 8. Skeletons

Skeletons are supernatural creatures that climb up the side of the ship from the sea.

They look like the skeletons from *Pirates of the Caribbean*. When they climb aboard, water drips and falls from them.

They are dangerous, but they should not behave like generic zombies.

They should sometimes be:

- Threatening
- Strange
- Inconvenient
- Slightly funny

### Possible behaviors

A skeleton might:

- Climb onto the ship.
- Damage cargo.
- Wander around.
- Knock on a lower-deck door.
- Attempt to open something.
- Fall off the ship.
- Appear to have no idea what it is doing.
- Attack the player.
- Interfere with ship operations.

The player should not always know whether a newly encountered skeleton is going to be a serious problem.

### The First Skeleton (0.8)

It climbs the hull out of the sea (slowly: there is time to catch it at the rail), steps aboard dripping, and dawdles about the main deck, wandering, standing about, sometimes going the wrong way. Then it goes below to the hold and smashes crates one at a time. It doesn't chase the player: it is after the cargo. But anyone who gets close gets swung at: both arms drawn back over its head for a moment (0.4 to 0.7 s, usually about 0.6), with a rattle, then the swing. Stepping back in time dodges it.

### Tone

Skeletons should be scary enough to create tension but funny enough that the game does not become straight horror.

Their animation is a good vehicle for the humor: chunky, deliberate, and deadpan.

A skeleton that climbs up into a burning deck anyway, catches fire, and drops back into the sea (section 9, 1.0) is the kind of moment to aim for.

---

# 9. Jerry — The Fire Dragon

Jerry is a large fire dragon that inhabits the Cursed Sea.

The player is warned about Jerry before their first voyage.

### Important Rules

Jerry:

- Does not specifically seek out light.
- Does not have a special attraction to boats because of their lights.
- Simply does not like boats.
- Can attack the ship if he sees it.
- Can be avoided if he does not see the player/ship.
- Is easier to spot in fog because his fire is highly visible.

### Fog

Fog should **not** make Jerry harder to find.

Instead, Jerry's fire should make him easier to identify against the fog.

A distant orange glow or silhouette can warn the player that Jerry is nearby.

### Player Response

If Jerry is nearby, the player may need to:

- Turn off lights.
- Stay out of sight.
- Avoid exposing themselves.
- Stop unnecessary activity.
- Wait for Jerry to leave.

The player does not need to fight Jerry.

Jerry is an environmental threat rather than a conventional boss.

### Jerry, Designed (1.0)

Decided with Wayne, 2026-10-17. Every number here is a starting point, to be tuned by playing.

**When he comes.** At most once a night, and not every night (about a 70% chance), at a time the director picks somewhere in the middle half of the night, so never at a fixed hour. While he is close the director sends no new skeletons; skeletons already aboard carry on. He counts as threat time for pacing (section 5.4).

**How he comes and goes.** First an orange glow on the horizon, about 30 s before he is close enough to see the ship: that is the warning. Then he flies past the ship in a straight line, near or far, and away over the other horizon: about a minute and a half in all. He passes by; he doesn't circle (Wayne, 2026-10-31: circling would mean he had seen the ship). He only turns in if he has seen it. His glow lights up the sky and the fogged sea around him, centered on him, so the dragon himself reads as the fire (D-103). He can be heard too: a distant roar when he appears, then wingbeats or a low rumble that grow as he comes closer.

**What he sees.** He does not seek out light (rules above), but light decides how far off he can see the ship:
- **Lights on:** from far away.
- **Lights off:** only up close, if his path passes near.
- **A gunshot** gives the ship away for a moment, at long range, lights or not. Shooting a skeleton while Jerry is about is a real risk.
- **Shooting at Jerry** does him no harm, gives the ship away, and brings him in faster than being seen would.
- **Fog** shortens his sight just as it shortens the player's, while his fire still shows through it: in fog the player has the edge.

**Suspicion.** A hidden level rises while he can see the ship and falls while he can't, more slowly than it rises, so a near miss leaves the player on edge. It builds slowly on purpose: enough time to get to the lights, not enough to stop being stressed (about 20 s of being seen from first sight to the attack). There is no meter on screen. The player reads it from what he does: drifting, then turning toward the ship, then a roar, then coming in. A dark ship he sees on a close pass fills it more slowly (about 45 s): a scare to ride out, unless a gunshot gives the ship away (D-098).

**If he sees the ship: the attack.** One pass of fire breath along the ship. It is meant to be a heavy setback, because it can be avoided: far more than a minor inconvenience, and never a game over. A delivery is still passable after it if the player responds well, even after failing to put the lights out in time.
- **Everything breaks:** the electrics (as when a skeleton smashes the panel), several cargo lashings come loose, and the COMPASS™ is thrown off course. The boiler is spared.
- **Anyone on the open deck blacks out,** for less time than a skeleton's blackout (about 15 s instead of 30): the fire is punishment enough.
- **A fire starts** where the breath lands on the main deck (milestone 4b, below). A burning ship is a lit ship: while the fire burns and Jerry hasn't left, he can see it.

**Fire (milestone 4b).** The fire spreads in steps through the ship, along the decks and down the ladders, and destroys what it reaches: crates, the electrical panel, the cameras. It never sinks the ship. Left alone it burns itself out after a while, at a heavy cost. It can always be put out. **Smoke** (Wayne, 2026-10-17): a burning deck fills with heavy smoke, and the decks below it too, so what you can see shrinks to a few meters: still enough to find your way, but a real part of the challenge, and true to real fires, where visibility is close to nothing. The cameras see no further through it. To tune by playing.
- **The extinguisher** hangs in the boiler room. While it is in hand the player can't use a weapon or work on anything. It has a limited charge, enough for a fire handled decently, refilled at its place in the boiler room. Putting it down (the same button as putting a weapon away) leaves it where the player stands, so it may need fetching later.
- **Skeletons don't climb aboard while the main deck burns.** Now and then, rarely, one tries anyway: it climbs up into the flames, catches fire, and drops back into the sea (section 8). A burning skeleton that makes it aboard and spreads the fire is a possible later joke, not planned.

**Still to decide:** what Jerry finally looks like (for now, a blocky greybox dragon shape in the fire colors, with a glow that reads through the fog bands) and how his visits change across deliveries (milestone 7). His path is decided (1.1): he passes by.

---

# 10. Weather

Storms are a major environmental factor.

They should affect the ship and the player's decision-making.

Potential effects:

- Reduced visibility
- Larger waves
- **Stronger ship motion** (see section 6.7)
- Cargo instability
- Increased difficulty operating the ship
- Increased maintenance problems
- More difficult navigation
- More dangerous deck movement
- More static on camera feeds

**Storms are visible before they arrive.** A coming storm appears in the distance on the horizon, giving the player time to prepare. Distant storms are drawn with very low detail (heavily LOD'd) and become more detailed as they approach.

Weather also changes the sky. On clear, calm nights the stars are out; as conditions worsen, haze veils the sky and the stars thin out, and in a storm they are gone. A sky that loses its stars is itself a warning. Clouds (section 18.1) come and go with the weather too: scattered on a clear night, heavy and low ahead of a storm.

Storms should not simply be scripted jumpscare events.

They should change how the player operates the ship.

Weather is expressed through a **sea state** (for example calm, moderate, storm), which controls wave size and ship motion, and a **visibility** (from clear to thick fog). Storms are changes in conditions, not one-off scripted events.

### Fog and Visibility

**Fog is its own condition, not just part of storms.** A night can be perfectly calm and thick with fog, or rough with clear air and a long view. Sea state and visibility change independently, which gives the nights more variety and helps the atmosphere: a calm sea in thick fog feels very different from a clear calm night.

Fog shortens how far the player (and the cameras) can see, and it can veil the sky and hide the stars. Jerry's fire still reads clearly against it (section 9).

---

# 11. The Cursed Sea

The Cursed Sea is supernatural, but the game does not need to explain every strange thing about it.

Examples of unexplained phenomena may include:

- Skeletons appearing from underwater
- Jerry
- Strange weather
- Unusual navigation
- Other future supernatural events

The world accepts these things as facts.

### World Rule

> **Not everything needs an explanation.**

If the player asks why something works that way, the answer may simply be:

> "Nobody knows."

---

# 12. Navigation

Navigation should be a strategic system.

The player may use:

- Compass
- Autopilot
- Charts
- Cameras
- Visual navigation
- Other ship instruments

### COMPASS™

The game's world can contain a fictional commercial compass system.

Older versions may drift over time, requiring the latest version.

This is intentionally absurd and is not treated as an important mystery.

**Calibration is a chore** (section 5.4). The autopilot steers by the COMPASS™, and the COMPASS™ drifts, so the ship slowly wanders off course. Calibrating it on the bridge puts the ship back on course. Leaving it too long makes the voyage late (section 5.3). As the ship ages over the deliveries, the COMPASS™ drifts faster.

After calibrating, it holds true for a while (20 to 30 seconds) before drifting again, so the player can see the fix took. A warning lamp on the COMPASS™ blinks once the drift has become a problem (0.8).

---

# 13. Example Introduction

This conversation takes place on shore, in the pre-rendered intro video.

The player's employer should be unusually calm about the dangers of the Cursed Sea.

The conversation establishes the game's tone without making the supernatural elements seem mysterious.

Example:

> **Employer:** "Alright, here's your shipment. Twelve packages of medicine. Take them across the Cursed Sea and deliver them."
>
> **Player:** "Anything I should know?"
>
> **Employer:** "Keep the boiler below 90, watch the weather, keep the skeletons off the boat, and if you see Jerry, turn the lights off."
>
> **Player:** "Who is Jerry?"
>
> **Employer:** "Oh, Jerry is the dragon thing."
>
> **Player:** "...the dragon thing?"
>
> **Employer:** "Yeah. You'll be fine. Just don't let him see you."
>
> **Player:** "What kind of skeletons?"
>
> **Employer:** "Have you seen *Pirates of the Caribbean*?"
>
> **Player:** "Yes..."
>
> **Employer:** "Then you should know what they look like."

The employer does not behave as though any of this is unusual.

---

# 14. Example Delivery Scene

After completing a voyage, the player arrives at the destination. This scene is part of the pre-rendered arrival video, not gameplay.

> **Player:** "Here is your shipment of medicine."
>
> **Receiver:** "Oh, thanks! All twelve packages there?"
>
> **Player:** "Before I answer that... why do you have an Australian accent? I went west, not south then east."
>
> **Receiver:** "I don't know what you're talking about. Where did you even come from?"
>
> **Player:** "Europe."
>
> **Receiver:** "Ohhh, Europe. You did go south then east."
>
> **Player:** "Hm... alright. Why did I go that way? My compass was fine."
>
> **Receiver:** "Eh, every few years you need to get the latest version of COMPASS™ because the older versions drift over time."
>
> **Player:** "How does that work?"
>
> **Receiver:** "I don't know. Why do skeletons somehow appear under the ocean?"
>
> **Player:** "...good point."
>
> **Receiver:** "Anyway, yes. All twelve packages are here."

This kind of dialogue establishes the game's deadpan humor without making the game a comedy.

---

# 15. Tone

The target tone is:

**Strategic → Atmospheric → Strange → Occasionally Funny → Occasionally Scary**

Not:

**Horror → Jumpscare → Horror → Jumpscare**

The player should spend most of the game managing the ship and shipment.

The supernatural elements interrupt that routine.

---

# 16. Progression

Progression is the endless sequence of deliveries described in 5.2. Each passed delivery leads to a harder one; a failed delivery is retried.

Difficulty rises from three sources, all of them in the world rather than in the player's equipment:

1. **Routes:** each delivery takes a more dangerous route: stronger and more frequent storms, rougher sea states, more hazardous waters.
2. **Ship age:** the same ship gets older with every delivery. Boiler problems, leaks, camera dropouts, and other breakdowns happen more often.
3. **Enemies:** more skeletons, and more frequent visits from Jerry and other supernatural trouble.

A rough shape of the curve:

### Early Deliveries
- Basic ship operation
- Occasional boiler problems
- A few skeletons
- Mostly calm or moderate seas
- Introduction to Jerry

### Mid Deliveries
- Stormier routes
- Breakdowns overlapping with threats
- More skeleton activity
- Harder decisions about leaving the bridge

### Late Deliveries
- Several problems at once, most of the night
- Severe storms and rough seas
- An unreliable old ship
- Frequent supernatural threats

Progression should primarily increase **decision complexity**, not simply enemy health or enemy count.

---

# 17. No Economy or Upgrades

TCS has **no money, no shop, and no upgrades**. The ship and equipment stay the same; only the conditions get worse. Success is measured purely by delivering enough packages intact to continue.

This keeps every delivery about the same question: can you keep this ship together tonight?

---

# 18. Presentation

### 18.1 Visual Style

TCS uses a **retro low-poly look at a low resolution**, inspired by **early Doom** (the world, lighting, and sprite-era feel) and **Vampire Survivors** (bold, readable, chunky feedback and UI).

These two are references for the **look only**. They do not describe how the game plays. TCS is a first-person 3D game with a real, continuous ship.

**The style is a deliberate choice, not a limitation.** It should be obvious that the game looks this way on purpose. To achieve that, the look follows a small set of consistent rules:

- **One low internal resolution** for the whole picture, scaled up cleanly with sharp pixels.
- **One limited color depth** (a few levels per color channel plus hand-picked shades, D-100), with each material having a light-to-dark range per light color.
- **Banded lighting and fog** (stepped, dithered transitions rather than smooth gradients).
- **Intentionally low-poly models.** Models may be fairly detailed, but it is the low resolution that produces the style. A skeleton is around 500 triangles at most.
- **One consistent pixel density** for art and in-game UI, including a pixel font and chunky gauges.
- **Chunky, keyframed animation** rather than smooth, realistic animation.
- **Deliberate imperfections only.** Accidental shimmer, smooth high-resolution elements, or mixed pixel sizes count as bugs, not style.

Because the style does much of the visual work, development effort can go into making the *systems* great rather than chasing graphical fidelity.

**Atmosphere direction:**

- **Dark overall.** It is night on a cursed sea; the palette leans dark.
- **Open in the distance.** On clear nights the player can see a long way, out to an open horizon. Visibility is part of the weather: sometimes it is foggy, sometimes it is clear, independent of how rough the sea is (section 10).
- **The night sky.** On clear nights the sky is full of small stars that twinkle subtly (each steps between a few nearby palette colors rather than fading). The sky is a little lighter at the horizon and darkest overhead, in visible bands. Haze, fog, and storms hide the stars.
- **Meteor showers (planned).** Occasionally, on a clear night, a meteor shower crosses the sky: a few quick single-pixel streaks at a time, in palette colors and stepped like the stars, for a while and then gone. It is a small, nice-looking event, a reward for a clear night; it changes nothing in play. It costs essentially nothing to draw. When a shower happens is decided by the simulation's seeded randomness, like other weather.
- **Clouds (planned).** Clouds are blocky, in the spirit of Minecraft's clouds, but with depth: built from chunky blocks, thicker in the middle and thinning toward the edges, so each cloud has a rounded, volumetric shape like a real cloud. They drift across the night sky in palette colors, lit faintly by the stars, and hide the stars (and meteors) behind them. Storm clouds are heavier and lower; a storm on the horizon (section 10) shows as a wall of them.
- **A dark sea and no moon.** There is no moon (1.0). The sea is mostly blue-black under starlight, readable as shapes and a horizon, never as detail (section 6.4).
- **Storms on the horizon.** Approaching storms are visible far away, drawn with very low detail, and gain detail as they close in (see section 10).
- **No land in sight.** Only sea and sky during play (see section 5).
- **The ship** is a big pirate ship repurposed as a cargo vessel, in a **dark, spruce-like wood**.

**Readability comes first.** Threats, cargo state, and ship status must stay legible in darkness, fog, and storms. Jerry's fire should read clearly as a glow against fog.

**Hardware range.** The game should run on a wide range of devices, including older integrated graphics. Graphics settings may offer extras for stronger hardware (for example, live lighting, more particle effects, and a higher internal resolution up to a limit), but higher settings must never break the retro style.

### 18.2 Lighting Look

Lights (lanterns, candles, electric lights) should feel distinct and individually meaningful. Switching lights on and off is a core interaction, so the effect must be immediate and clear.

With no moon (1.0), the ship's lights are the main light at night; starlight alone shows shapes, never detail. Near-black must still read: outlines against the sky and moving figures stay visible in the darkest bands, so darkness is dangerous, not blind.

Characters and creatures should be lit consistently with the ship around them.

### 18.3 Audio

The game uses **real, recorded-style sound** rather than chiptune.

Sound carries much of the atmosphere:

- Creaking wood
- Hissing steam and boiler sounds
- Waves against the hull
- Distant thuds and strange noises
- Skeletons climbing and knocking

Camera feeds can have their own degraded audio to match the VHS look.

Whether to blend in any retro-style sound is still undecided.

### 18.4 In-Game UI

All player-facing UI (gauges, the boiler dial, camera monitors, prompts) uses the same pixel look as the rest of the game, not a separate crisp high-resolution style.

**Interaction prompts:** when the player faces something they can work on, the bottom of the screen reads "HOLD E TO CALIBRATE THE COMPASS" (or "TURN THE VALVE", "TIGHTEN THE LASHINGS"). The button named is whatever interact is bound to, on the device the player used last: E on a keyboard by default, X on an Xbox pad, □ on a PlayStation pad. While they hold it, a small progress bar fills under the prompt, and a working sound repeats (a click, a ratchet, a creak). Text uses an uppercase pixel font.

**Weapon and health** (0.8): with a weapon out, a small readout in the corner shows it and its state ("FLINTLOCK - LOADED") and the shots in the pouch; facing a job with a weapon out, the prompt asks the player to put it away ("PRESS F TO FREE YOUR HANDS"). Health shows only as a red border (section 4), and blacking out as a dark card with a countdown. The delivery report on arrival is a dark card too (until the arrival video exists).

---

# 19. Comfort and Accessibility

A rocking ship is part of the experience, but it should never make anyone feel unwell.

Planned options:

- **Motion comfort setting:** scales camera tilt, view bob, and stumbles from none to full.
- **Graphics options** covering resolution cap, effects, and lighting quality.
- **Gamepad support** alongside keyboard and mouse.

Further accessibility options (subtitles, adjustable text size, and so on) can be added as the game develops.

---

# 20. Platforms and Scope

TCS began as a small, non-commercial project, with a small Steam release as the most it was expected to become. That scope remains:

- **Small game, tightly scoped.** One ship, one sea, a focused set of systems.
- **Desktop first.** Windows, Linux, and macOS are the target platforms. Phone or touch support is possible later but is not a current goal.
- **Built to commercial standards.** If TCS becomes a real commercial product, the game and its engine should already be solid enough to ship.
- **Single-player** at launch. Multiplayer is not planned, but the engine is built **host-authoritative** from the start (one machine runs the real simulation; single-player is a host with nobody connected), so co-op could be added later without a rewrite.
- **Runs on anything, like Doom.** Players will try it on hardware it was never meant for. The game should degrade gracefully through many fallbacks (lower tick rate, simpler rendering, lower detail) rather than refusing to run. Developer tools must cost essentially nothing during normal play, or be disabled entirely.
- **Tick rate can drop to 30 live.** On weaker devices the simulation falls back from 60 to 30 ticks per second while playing, without anything behaving differently.
- **Stress target: the original Raspberry Pi Zero (2015).** The simulation must hold a steady tick rate there (30 at minimum), headless (no rendering), as a stand-in for heavily thermal-throttled devices such as phones. Going from the end of the intro video to being out at sea must take about 10 seconds on its slow microSD storage, with assets loading in stages (the ship first, then details, then enemies). Technical detail is in the engine handoff.

---

# 21. Technology Direction

TCS is built on a **custom game engine created alongside it**, not on an existing engine such as Godot or Unity.

- Written in **Rust**, as a native application (not browser-based).
- The engine is designed to be **expandable and reusable** for other games, with the aim of commercial-grade quality, but it only includes features that TCS actually needs.
- It uses **mature external libraries** wherever they save time.
- It supports **swapping renderers live**, and includes an in-game **explorer** for inspecting scenes.
- A **CPU software renderer** is a planned option for very low-end hardware, though it is not a top priority.
- The game's simulation (boiler, cargo, weather, creatures, Jerry, the clock) is kept separate from rendering, so whole voyages can be tested without drawing anything.

Full technical detail lives in the separate engine handoff document (`ENGINE_HANDOFF.md`). **If this document and the engine handoff disagree about game design, this document wins. If they disagree about technology, the handoff wins.**

---

# 22. Development Plan

### 22.1 Engine Foundations (Phase 0)
A window, input, a stable game loop, profiling, and automated builds. No game content.

### 22.2 Vertical Slice: Greybox Feel Test (Phase 1)
A playable, untextured ship built on the engine, answering four questions:

1. Does the low-resolution palette and dither look read as intentional?
2. Does walking a tilting ship feel good and comfortable?
3. Does visual shimmer on moving edges bother the player?
4. What walk and run speeds feel right across three decks?

Contents: a boxy 3-deck ship, an ocean driven by waves, ship sway, a first-person controller, sea-state controls, and a comfort setting. No creatures, boiler, or cargo yet.

**Status (2026-10-07):** complete (Phase 1 done). Built, playable, and feel-tested. All four questions are answered: (1) the palette and dither read as intentional; (2) walking and running on the tilting ship feel good, and stumbles feel like the character actually stumbling, as intended, not like accidental physics sliding; (3) shimmer on moving edges is not a problem; (4) the walking pace feels right as built (section 6.6).

### 22.3 First Playable Voyage
Once the feel questions are answered, the first full voyage adds the original prototype contents:

- The ship (a big repurposed pirate ship)
- One cargo shipment with simple tracking (packages intact vs. required)
- One working camera (VHS-style)
- Boiler problems (2 or 3 per voyage)
- One skeleton
- One weapon
- One storm
- One basic Jerry encounter
- The night clock, the ship's bell, and arrival by voyage progress (section 5.3)
- The director and two chores: COMPASS™ calibration and cargo lashings (section 5.4)
- Placeholder intro and arrival (no land in sight during play)
- The delivery report, with retry on failure

**Goal:** prove that operating this weird ship while dealing with supernatural problems is fun. The goal is **not** to build the whole game at once.

**Status (2026-10-14):** the systems core is playable on the greybox: the night clock and bell, arrival by progress, the director, boiler problems, COMPASS™ calibration, cargo lashings with 8 crates (6 needed), "HOLD E TO ..." prompts, and the delivery report with retry on failure (a placeholder card for now). The first skeleton is in (GDD 8): it climbs the hull, dawdles on the main deck, then goes below and smashes crates. Both weapons are in (GDD 7): the flintlock and musket, aim that drifts with the deck, a pouch, and the ammunition locker on the bridge. Getting too close to a skeleton earns a swing; three hits black the player out where they fell, for a counted-down 30 seconds. Work needs free hands: the weapon is put away first. Pacing is tuned to an interim 40% quiet (section 5.4), and milestone 2 is closed (Wayne played it: the skeleton count is right for now). **The cameras are in** (section 6.3, milestone 3 closed 2026-10-14): the station under the quarterdeck, a battery the boiler charges (2 minutes of watching), four auto-panning cameras including a top-down view from the mast, the fullscreen VHS-style feed, and electrics that skeletons and a vented boiler can damage, repaired at the panel. **Jerry is in** (section 9, milestone 4a closed 2026-11-01): his visits, the ship's lights and switches, and the breath. Not yet: the fire (4b), storms beyond sea-state motion, and the intro and arrival videos.

### 22.4 Milestones After the Greybox

1. **Systems core:** night clock and bell, voyage progress, the director, boiler problems, COMPASS™ calibration, cargo lashings and tracking. **Done** (2026-10-10; the headless voyage runner deferred).
2. **Skeleton and weapon:** one skeleton climbing the hull with dripping water, one weapon with limited ammunition. **Done** (2026-10-12), with both weapons, health, and interim pacing (0.8); the dripping water moved to the lighting pass.
3. **VHS camera feed.** **Done** (2026-10-14): the camera station, battery, four cameras, the fullscreen VHS feed, damage and repair (section 6.3, 0.9).
4. **Jerry encounter** (designed in 1.0, section 9), in two parts:
   - **4a, Jerry:** **Done** (2026-11-01). no moon and starlight, the ship's lights and the switch, Jerry's visit (glow, sounds, path), what he sees and the hidden suspicion, and the attack breaking the systems and blacking out anyone on deck. After playing (Wayne, 2026-10-17), still in 4a: the look moves from one hand-picked palette to a limited color depth (its own step, so light can have color), then Jerry's glow lights up the whole horizon in his direction, and the dark gets darker (the sky and sea brighter than the ship, which shows as a near-black shape against them). Built: the color depth (D-100), the darker night (D-101), and the glow over the sky and the fogged sea (D-102), centered on Jerry, who now passes by instead of circling (D-103).
   - **4b, fire:** the spreading fire, the extinguisher, skeletons kept off a burning deck (and the rare one that tries). **Comes after the lighting pass (5)** (Wayne, 2026-10-17): fire is mostly light (its glow, light spreading orange across the deck, smoke in the dark), so it is built once the lighting exists.
5. **Lighting pass:** Designed 2026-11-01 (D-105): baked at mesh corners on ~0.75 m cells for every setting; live lights come with the fire (4b); a bridge switch and a below-deck switch. **Built so far:** the lights and switches (D-106), the bake and its tools (D-107, D-108), and baked light drawn, with the ship's lamps placed (D-109), and creatures and props lit from a grid of baked light, so they match the ship around them (section 18.2, D-110), and a lantern drawn at every lamp, lit by its own switch (D-111), and water dripping off the skeletons as they climb aboard and for a while after (section 8, D-112). Still to come: tuning by playing. Every setting uses the same baked light, toggled per switch while playing, since darkness is gameplay; only the fire (4b) is lit live, on top. Whether a high setting gets anything more is decided later.
6. **Audio pass.**
7. **Endless deliveries:** rising difficulty across deliveries (routes, ship age, enemies), including tougher skeletons and other enemy types (0.8) and melee weapons (1.0: quiet, so a way to deal with skeletons while Jerry is about, but a skeleton takes 3 to 5 hits and tougher ones many more; each hit should stagger it and cancel its swing, or melee is a trap), retry on failure, intro and arrival videos, and a Steam-ready build.
8. **Sky and weather extras** (with the weather work): real storms, seen on the horizon before they arrive (the "one storm" of 22.3, 0.8); fog that varies on its own (section 10), blocky clouds (section 18.1), and occasional meteor showers on clear nights (section 18.1). Hatch covers (section 6.6) also come in a later milestone.

---

# 23. Design Rules

1. **Strategy is the primary genre.**
2. **Horror is atmospheric, not constant.**
3. **Humor is occasional and deadpan.**
4. **The player is a worker, not a pirate hero.**
5. **The ship is strange because it is fun, not because the timeline is a mystery.**
6. **Jerry is a creature, not a boss fight.**
7. **Skeletons can be scary and stupid at the same time.**
8. **The player should have multiple problems competing for their attention.**
9. **Not every strange thing needs an explanation.**
10. **The game should feel like its own game, not a FNAF clone.**
11. **Small maintenance problems should add texture without becoming a full ship-engineering simulator.**
12. **The game should reward good decisions rather than constant combat.**
13. **The retro look is a deliberate choice, not a limitation.** It follows consistent rules and never breaks them by accident.
14. **Ship motion is a feature with an off switch.** It shapes gameplay, and it must be adjustable for comfort.
15. **Degraded information costs detail, never fairness.** Threats stay readable even through static, fog, and darkness.
16. **Travel time on the ship is a real cost.** Walking between stations is part of the strategy.
17. **The world gets harder; the player does not get stronger.** No money, no upgrades. Progress means surviving the next delivery.
18. **The sea is all there is.** No land is ever in sight during play.

---

# 24. Open Design Questions

These are intentionally undecided and should be resolved during development.

**Ship and movement**
- Exact ship layout (target: 3 full decks plus the quarterdeck)
- Hatch covers: how opening and closing them works (section 6.6)
- Cameras for the hull sides or the engine room, and the final camera set on the final ship

**Systems**
- Exact cargo system
- How navigation works beyond COMPASS™ calibration (charts, course changes)
- Exact storm mechanics beyond sea-state-driven motion
- Skeleton types and behaviors
- Melee weapons (Wayne, 2026-10-10): each weapon with its own specialty; melee for close work, the flintlock for the middle distance, the musket for long shots. In 1.0: quiet (no gunshot to give the ship away to Jerry), but 3 to 5 hits per skeleton and many more for tougher ones; planned with milestone 7
- More enemy types beyond the skeletons and Jerry (Wayne, 2026-10-10), for example more durable skeletons, which would give the musket's power a reason to exist
- Jerry's final look (his detection and attack were designed in 1.0, his path in 1.1)
- How many packages each delivery requires, and how that scales
- How routes differ from one delivery to the next
- How ship aging works (what breaks, how much more often)
- How the difficulty curve scales over many deliveries

**World and story**
- Story and lore depth
- Additional supernatural creatures

**Videos**
- How the intro and arrival videos are made and played (see the engine handoff)
- Whether every delivery has its own intro and arrival, or they are shared

**Presentation and audio**
- Final colors and art direction details (the color depth itself is set: D-100)
- Audio sourcing and whether any retro-style sound is mixed in
- Final title (TCS is a working shorthand)

**Scope**
- Final voyage length (working target: 14 to 18 minutes)
- Whether co-op multiplayer is ever added (single-player at launch; the engine is ready for it)
- Phone/touch support (possible later, not a current goal)

**Resolved since 0.1:** perspective (first-person), art direction (retro low-poly, Doom + Vampire Survivors stylization), engine direction (custom, Rust, reusable), ship structure (continuous multi-deck, real floors), ship motion (vital, procedural), camera style (VHS-like), audio direction (real sounds), voyage length target, and platform direction (desktop first).

**Resolved in 0.3:** no economy or upgrades; endless deliveries with rising difficulty from routes, ship age, and enemies; failure means retrying the delivery; the game has no defined ending; intro and arrival are pre-rendered videos; no land is visible during play; atmosphere direction (dark, open distance, variable fog, distant storms, dark spruce ship); gameplay only at night at sea; Raspberry Pi Zero stress target; live fallback to 30 ticks per second; many low-end fallbacks; host-authoritative architecture for possible future co-op.

**Resolved in 0.4:** the night sky has stars that twinkle subtly and disappear in haze and storms; the sea is dark, lit only where waves face the moon.

**Resolved in 0.5:** walking, running, and climbing speeds (confirmed by feel in the greybox); fog is a weather condition of its own, independent of storms; occasional meteor showers on clear nights; the engine is ready for co-op if it is ever added (the simulation state can be saved and restored, and players can join and leave).

**Resolved in 0.6:** the Phase 1 greybox feel test: the palette and dither look intentional, walking and running on the tilting ship feel good, stumbles read as the character stumbling (not accidental physics), and shimmer on moving edges is not a problem; the sea never shows inside the ship; clouds will be blocky, with more depth in the middle.

**Resolved in 0.9:** how the cameras work (a station on the electrical deck, a battery charged by the boiler, a boot delay, fullscreen feeds that auto-pan, static on flipping and on a low battery, electrical damage repaired by hand) and the final ship's decks (3 full decks plus the quarterdeck).

**Resolved in 1.0:** Jerry's detection, suspicion, and attack; fire and the extinguisher; no moon (starlight shows shapes only); the ship's lights (one switch for now, lanterns and a cabin light later).

**Resolved in 1.1:** color depth instead of one palette (light has color); how dark the night is; Jerry passes by and never circles; his glow centers on him; how the ship is lit (baked for every setting, live only for fire) and its two light switches.

**Resolved in 0.7:** how the night clock works (dusk to dawn, read on the bridge, a bell each hour; arrival by progress, so only mistakes make a voyage late), how often the boiler acts up (2 or 3 times per voyage), and the pacing (threats are the heart of the night, about 10% of it quiet; chores add pressure, never busywork).

---

# 25. One-Sentence Pitch

> **Operate a strangely modern wooden cargo ship across the Cursed Sea, keep the shipment intact, maintain the vessel, survive storms and skeletons, and make sure Jerry doesn't see you.**
