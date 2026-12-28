// How the game tells the story. Adapted from the novel (dreamland.typ, the canon) and from the
// original game design (i-am-synthetic/). Quoted dialogue is the author's own; nothing else is spoken.
#set document(title: "Dreamland: game storyboard")
#set page(paper: "a4", margin: 2cm, numbering: "1")
#set text(font: "Libertinus Serif", size: 10.5pt, lang: "en")
#set par(justify: true)
#show heading.where(level: 1): set text(17pt)
#show heading: set block(above: 1.4em, below: 0.8em)
#let open(body) = block(width: 100%, inset: 8pt, stroke: (left: 2pt + rgb("#c8742c")), fill: rgb("#fdf4ea"))[*Undecided.* #body]
#let scene(n, title, where, body, says: none, teaches: none) = block(width: 100%, breakable: false, inset: 10pt, stroke: 0.5pt + gray, radius: 3pt, below: 1em)[
  #text(12pt, weight: "bold")[#n. #title] #h(1fr) #text(fill: gray.darken(30%), where)
  #v(-0.3em)
  #body
  #if says != none [#v(0.2em) #emph(says)]
  #if teaches != none [#v(0.2em) #text(fill: rgb("#2a62a8"))[*Teaches:* #teaches]]
]

#align(center, text(24pt, tracking: 0.08em)[DREAMLAND])
#align(center)[Game storyboard]

= How the game and the novel fit

- The game opens the way _I am Synthetic_ opens: the third comes out of the machine in the laboratory.
- The start of the novel is the hidden past. The player finds it out through the game.
- The world of the game was created by the events of the novel.
- Early levels may show traces of the novel (Alan's walls, the gate, the microphone, the jungle), but nobody explains them.
- Parts of _I am Synthetic_ can change to fit the novel.

#open[How and why the novel's events lead to the game's world.]

= Characters

- *The third* is who you play. He has no name at the start and for a good while after. His face goes from blank white to a real face over the story. He cannot see humans, which is why the first human boss is invisible. He flies on blue electricity.
- *Dan* is the second. He finds the third, teaches him to fight, and can see far into the past. His name doesn't come up in the game for now.
- *The first* is the masked man. He is nameless in the story so far.
- Nobody is called by a number as a name. "The first", "the second" and "the third" are only ways to refer to them, and are what files and code use.

= The robots

#grid(columns: (1fr, 1fr), gutter: 12pt,
  image("../art/previews/robot_front.png"), image("../art/previews/flyer_front.png"))

A dome that is flat underneath, angry eyes, a leafy sprout on top, thin curved legs and big pointed feet. No arms. It stabs with its feet, and it can't grab. A second version flies, on larger sprout leaves. They tire: it has to land and fight on foot until they are rested.

= Rules of the fight

- A 3D fighter that should feel close to Smash Melee.
- Energy: too much or too little and you black out. Punches, kicks and throws gain it. Flying and everything electric spends it. There is no energy mechanic outside, between fights.
- Attacks beat grabs, grabs beat shields, shields beat attacks, evading beats grabs.
- Opponents start as simple scripted AI. Later they are trained agents that can learn from people playing.

= The opening

#scene(1, "The machine", "Laboratory")[The machine opens and the third steps out, faceless. Somebody has worked here for years: shelves of tapes and binders, a bench, a board full of notes nobody can read. A red recorder sits on the table, under a lamp that was left on.]
#scene(2, "The recording", "Laboratory", says: ["After many years, I've finally replicated the experiment successfully. Today I will release all information regarding it, as it is necessary to further the evolution of technology."], teaches: [moving, looking, interacting])[He bends over it and listens. When it ends, the door opens and he leaves.]
#scene(3, "The key", "Outside", teaches: [jump, then double jump])[Old, overgrown walls on both sides. Stacked boxes lead up to a key. A tall gate is shut, with a microphone in the wall above it.]
#scene(4, "Up the wall", "Outside", teaches: [wall jump])[The path ends at a cliff. A narrow shaft between two walls is the way up.]
#scene(5, "The house", "Dan's house", says: ["Fascinating... so I was right."])[Curtains, firewood, a barrel for the rain: somebody lives here. The key opens the door. Dan is behind it.]
#scene(6, "The robot", "The yard", says: ["Let's see what you can do."])[A robot with a sprout on its head. \*stab\* \*stab\*]
#scene(7, "End lag", "The yard", teaches: [jab, jab, jab while it recovers from a missed attack])[It misses, and is open while it recovers.]
#scene(8, "Out of shield", "The yard", says: ["He is attacking you, he can't grab, so shield his attack and counterattack from jumping out of your shield."], teaches: [shield, then punish])[The attack is slow and heavy. Blocked, it leaves the robot wide open.]
#scene(9, "Blackout", "The yard", says: ["Interesting." #linebreak() "You ran out of energy." #linebreak() "I've never seen this before. If you have too much energy you will also black out."], teaches: [the energy meter])[The third collapses. Dan comes over, a hand at his chin, and kneels beside him.]
#scene(10, "The gloves", "The yard", says: ["I made you these gloves to take energy from the robots." #linebreak() "I don't feel like explaining right now, but I'm going to teach you to fight so you can do something for me."])[He gets up, and looks at what is on his hands. Dan talks to him face to face.]
#scene(11, "Training", "The yard")[Lots of it: the walking robot, then the flying one.]
#scene(12, "In the air", "The yard", teaches: [flying freely])[With the gloves he can fly outside fights too. The yard is his until he goes to Dan.]

= After the opening

A later enemy can grab, and teaches the lesson the first robots can't: evading beats grabs.

Not adapted yet. The original plan is in `i-am-synthetic/`: leave the base, find a boarded door, go through the level and up a building to the boss, bring the energy orb back.

#figure(image("i-am-synthetic/drawings/storyboard.png", height: 17cm), caption: [The original storyboard])
#figure(image("i-am-synthetic/drawings/level-flow.png", height: 14cm), caption: [The original level flow])
