# asd.4op features

Everything asd.4op is meant to do, with where each part stands.

Legend: ✅ done · 🟡 partly · ⬜ not yet · ➖ not planned

## Operators
- ✅ Four operators, each heard or modulating another
- ✅ Twelve routing algorithms, from a full stack to all four in parallel; the twelfth is D into B and C,
  and both into A
- ✅ Ratio tuning, coarse (×0.5, then whole up to ×48) and fine, which raises the coarse ratio by up to as much again: at
  498, ×1 is ×1.498 and ×2 is ×2.996. The ratio they make together stands between the two knobs and in
  the graph
- ✅ Fixed-frequency mode, frequency × multiplier, 0.1 Hz to 20 kHz
- ✅ Output level per operator, by velocity and by key, both ways, 0 % in a new sound. At +100 % by
  velocity the softest note has 40 dB less than the hardest, which has the level as it is set; at −100 %
  the hardest has 40 dB less than the softest. At +100 % by key each octave above middle C is 12 dB
  more and each below 12 dB less, at −100 % the other way round, so −50 % on a modulator halves the FM
  with each octave up. No note goes above full level, and an operator at level 0 stays silent. When a
  voice starts its envelopes again for another note, that has its own levels and volume from its first
  sample on, and only what still sounds of the one before goes there in 1 to 5 ms, by the new attack, so
  that nothing clicks. In legato the levels by key glide in 5 ms. Sounds made with 0.1.0 keep the glide
  or the jump that they had. What is drawn is the level as it is set
- ⬜ Pitch by velocity, optionally in whole ratio steps
- ✅ Start phase, beside the wave, and restart-on-note or free-running phase
- ✅ Feedback on every operator, in every algorithm
- ✅ On/off per operator, with Alt and a click on it in the graph; ✅ copy one operator to another: hold
  Alt and drag it onto the other, which takes every setting and the drawn wave, as one change for the
  host
- 🟡 Waveforms per operator: ✅ sine, saw, square, triangle, band-limited at every note and sample
  rate, also when the pitch moves, with a harmonic count from 1 to 512; ✅ noise; ⬜ lo-fi sines and
  a few variants
- 🟡 Drawn waveforms from harmonic levels: ✅ 16, 32 or 64 partials, all, odd or even, saved with
  the sound, started from a sine, saw, square or triangle, new levels fade in without a click;
  ✅ drawn with the pointer: drag across the bars, click one, or double-click it to type
  its level (Enter, Tab to the next, Esc), each in whole tenths of a percent. A bar's height is its
  partial's amplitude on a linear scale, as a share of a full sine, at every size of the window:
  measured within 0.1 dB, nothing is turned down when they add up above 1. Bars that the series
  leaves out are empty; the pointer shows the bar's exact level. One drawing is one change of the
  project for the host;
  ✅ a phase for each partial, saved with the sound, shown by the line of the wave, and kept while its
  levels are drawn. No control sets them yet, a sound brings them; a shape to start from has none.
  Older versions load such a sound and play it without them;
  ⬜ drawing one cycle of the wave by hand; ⬜ extended above the drawn
  partials with a roll-off
- ✅ Phase modulation and feedback work on every waveform but noise, which has no phase. FM of a
  saw by sines is clean: a note whose partials would go above half the sample rate where its phase
  goes fastest plays its operators at twice the rate, so what belongs to no partial is at least 70 dB
  down and the partials keep their levels. Partials without room even there are left out, and come
  back softly as the modulation fades. A saw, a square or noise as the modulator, or strong feedback,
  throws the phase from one sample to the next, and that still folds
- 🟡 A second kind of FM for each modulator, "FM": ✅ "up" raises the frequency of the operators it
  modulates: that is multiplied by 1 + 16 × level × envelope × (1 + wave) / 2. So one amount moves the
  depth and the mean pitch together, and whatever moves the level or the FM depth does so. "Phase", as
  it always was, is what a new and every old sound has. Its switch is on the wave page of an operator, while
  that modulates another one
  - Several modulators of one operator add up what they raise it by, and those of the other kind move its
    phase beside that. A fixed frequency is raised as others are. Feedback stays phase modulation; on a
    modulator, strong feedback takes its wave more below 0, and the pitch with it
  - What is left of the sound after taking away the formula is 70 dB down, up to key 68 at five sample
    rates from 44.1 to 192 kHz; on higher keys only the highest partials are later, by the way back from
    twice the rate. A saw raised by a sine stays 80 dB clean under 20 kHz
    at 110 and 220 Hz, and 60 dB at 590 Hz raised by six times
  - The partials that a wave has go by its speed at each sample: all that have room while it is slow, and
    fewer where it is raised, without a step
  - With sync: a modulator that the same operator restarts begins again at the same moment as the one it
    raises. So a triangle at half that operator's ratio, from 270° on, is a ramp from 0 to 1 in each of its
    cycles. One that has another leader, or none, raises by its wave as it goes on through the restarts, and
    so does one that is restarted while the raised one is not. In a chain this holds from each to the next.
    An operator that restarts others does that at its pitch, which this does not move. Measured with such a
    ramp, up to six times: partials within 0.4 dB up to key 56 and 1 dB at key 68, what folds 70 dB down;
    at key 80 and 44.1 kHz within 2 dB and 55 dB down
  - Changed under a note, one kind fades out and the other in, in 10 ms
  - Notes with it are played at twice the rate: eight notes of a stack of four that all use it cost three
    times as much with sines, 1.5 times with a saw as the carrier. Without it nothing costs more
- ✅ Hard sync: "sync", beside the phase, names the operator that starts this one's wave again in each of
  its own cycles, at the start phase. The sound then has that operator's pitch, and this one's ratio
  shapes it. As in the algorithms only a later letter can lead (B, C or D for A), so D has no such knob.
  - It leads at any level, so it can be silent, but not when it is switched off. Its cycle is that of its
    pitch, with all that moves that, but not of FM, feedback or its own sync. Noise is not restarted
  - Each restart is at its exact moment between two samples, with every wave, with FM, and for each copy of
    unison by the same copy of the leader. What folds back is at least 80 dB below the loudest partial of
    a saw and 95 dB of a sine, also while the ratio moves (measured on two notes, C sharp 4 and C 6, at
    44.1 and 48 kHz). With FM of a saw by a sine too it is as clean as without sync
  - Turned on or to another leader under a note, the note goes over to it in 5 ms; turned off, it goes on
    from where it is
  - Notes with it are played at twice the rate: they cost two to three times as much, and up to five times
    with eight copies. Without it nothing costs more. Above 0.47 of the sample rate, 20.7 kHz at 44.1 kHz,
    they get quieter
  - What is drawn beside the knob is the wave without it; the main page draws the sound with it

## Envelopes
- ✅ One envelope per operator and one for the filter, drawn with a point for each level and time
  and one in the middle of each segment for its curve; the filter's on its page, under "envelope"
- ✅ Initial, peak, sustain and end levels; a note whose end level is not silent fades out in 5 ms
  once its releases are over · ⬜ an LFO envelope
- ✅ A curve for each of attack, decay and release: 0 % is straight, towards +100 % most of the way
  goes first, towards −100 % last; +100 % is the plain exponential (60 dB in the time). A straight
  attack pressed again keeps its slope, as it always did
- ✅ Loops: free (attack and decay again), every so many beats from the note (1/16 to 16), on
  every step of the song (1/32 to 4 bars) following its tempo, and one shot, which ignores
  note-off. A held level that changes glides there in 20 ms instead of jumping
- ✅ Times up to 60 s, of which the lower half of a knob has those up to 1.25 s, so short ones are easy
  to set; every stage takes its time and ends, at every sample rate, also one of a minute or one that
  leads almost nowhere
- ✅ Times by velocity and by key, both ways (at 100 % the hardest note's times halve, the
  softest's double; each octave above middle C halves them), and a global Time, 1 % to 1000 %,
  for every envelope, the pitch envelope's too
- ✅ While the pointer is on a point, or drags it, the header shows what the point is set to: its level
  and time, or its curve
- ⬜ Set all levels at once; copy an envelope to another operator

## Filter
- ✅ Low-pass, high-pass, band-pass and notch, for each voice; ⬜ a morph through them
- ✅ 12 and 24 dB slopes
- ✅ Cutoff, resonance, drive; its own envelope, up to 9 octaves both ways, and cutoff by velocity
  and key through the matrix. Drive bends at twice the sample rate, so at 25 % what folds back is at
  least 70 dB down. Notes with drive run ahead by the 5 samples that this takes, so they are heard when
  they are played; at 0 it does nothing and costs nothing
- ✅ A ladder in place of these, off in a new sound: "ladder", beside them, with 1 to 4 poles in place of the
  slope. Choosing another one keeps its settings, and the ladder comes back with the poles it had. Four
  stages of one pole in a loop with one soft limit after the first, heard after 1, 2, 3 or 4 of them, so 6,
  12, 18 or 24 dB. The limit bends at normal level already. Resonance takes from the bass, and drive, up to
  24 dB into the ladder, brings it back. From 60 % of resonance on it sounds by itself, within 5 cents of
  its frequency, up to where the loss of its stages ends it: at about 11 kHz at full resonance. It works at
  twice the sample rate, and a note runs ahead by the 5 samples that this takes. Envelope, velocity, key,
  matrix and LFO move it as they move the other filters
- ✅ The plot shows what the ladder does to a quiet sound. While it sounds by itself the peak goes out of the
  top, and the rest is what gets through beside its own tone (measured within 0.4 dB up to 1.7 times its
  frequency; around three times it, up to 5 dB off)
- ✅ Saturation of each note after the filter, off in a new sound: a knob beside drive, and under the plot
  its curve, while it is above 0 or a source moves it. Soft, warm, hard and fold; warm holds one side of the
  wave lower than the other, which brings even partials. The notes of a chord make no tones with each
  other. It works with every filter and without one, and leaves a wave of full height as high as it was
- ✅ With the ladder or the saturation on, the volume of the note acts after them, as the mean of the
  envelopes of its carriers by their levels. So a ladder that sounds by itself fades with its note. The
  volume falls no faster than to half in a millisecond, so a release of 0 does not click. What is below
  14.65 Hz is taken away at the end
- ✅ Shaper after the filter, on the whole sound: soft, hard and fold curves, drive up to +24 dB and
  dry/wet; bent at twice the sample rate, so even full drive on high notes keeps what folds back
  below hearing. On, it puts the sound 23 samples later, dry part too; off, it costs nothing

## LFO
- 🟡 Slow, 0.02 to 20 Hz, for each note by itself, or in time with the song from four bars to 1/32,
  dotted and triplet too; ⬜ slower, down to 50 s a cycle; ⬜ audio rate (up to about 12 kHz)
- 🟡 Sine, triangle, square and saw, with jumps rounded so they do not click; ⬜ band-limited at audio
  rate
- ✅ Random levels in place of the shape, one for each cycle, spread evenly over the whole height: sample
  and hold, where each is held until the next, and smooth noise, which goes from one to the next without
  a corner. Each note has its own, so the notes of a chord move apart. In time with the song all of them
  jump on the beat, and the place in the song and the key decide the levels, so a song sounds the same
  each time it is played from the same place; the same key has the same levels there. Freely, a render
  from the start is the same each time. A voice that goes on in legato keeps the levels of its first
  note; in mono every note has its own. The page draws an example. If a host turns random levels and
  drawn steps on together, the random ones play
- ✅ Up to 16 drawn steps in place of the shape, each a level both ways that is held until the next, in
  time with the song or freely; an operator's ratio as the target goes from one whole ratio to another
- ✅ Amount from −100 to +100 %, where a minus turns the shape upside down, so a saw can rise; start
  phase and fade in, up to 60 s
- ⬜ Rate by key; amount by velocity; retrigger; its own envelope
- ✅ Two targets from the shared list, which has every part of the sound that can be moved, each with an
  amount of its own; rate, phase and fade in are shared. On the same target the two amounts add up. A
  source that moves the LFO's amount moves both by the same, as one that moves the feedback does with
  all operators. The LFO does not move itself: its own rate and amount are not among its targets

## Pitch
- 🟡 Pitch envelope in three stages, for all operators or one, also at a fixed frequency: from an
  initial pitch to the amount (up to 60 semitones either way), on to a sustained pitch and to the
  one it ends on (each up to 96), which holds as long as the note sounds; ⬜ aimed at the LFO and
  one free target
- ✅ Its stages have times, curves (0 % is straight in semitones), loops, and times by velocity and
  by key like those of the other envelopes; a new sound's is a one shot, which the note's length
  does not change. Its page draws levels on a cube-root scale, so a semitone can be seen beside 96
- ✅ An envelope with any of these is followed with every sample, so even 36 semitones in 3 ms make
  no steps, and the wave after a fall is in the same place at every sample rate and block size, within
  0.02 ms; one with only an amount, an attack and a decay sounds
  as it always did, sample for sample
- ✅ Spread: two voices per note, up to 25 cents down on the left and up on the right; turned up
  while a note sounds, the second voice starts as the first one is, so nothing jumps. It does
  nothing to a note in unison, and its knob is grey then
- ✅ Glide, 0 to 2 s whatever the interval, between overlapping notes or between all of them;
  on top of the pitch envelope, the LFO and the matrix; an operator at a fixed frequency does not
  glide. In poly each new voice glides from the last note played. ⬜ Glide by MIDI CC
- ✅ Legato without restarting the envelopes · ✅ Transpose, 4 octaves either way
- ✅ Pitch bend: in a new sound the wheel moves the pitch by 2 semitones, as a route in the matrix that
  can be changed. A saved sound keeps the bend it has, or none · ⬜ per-note pitch bend

## Global
- ✅ Voices, 1 to 32 notes at once (16 in a new sound); a note that gives way to a newer one fades
  out in 5 ms instead of clicking, or is dropped if it has not made a sample yet, but for sounds made
  with 0.1.0; ✅ poly, mono and legato, where letting go of the newest
  key goes back to the one still held; ⬜ retrigger the same note
- ✅ Stereo out; with pan, pan by key and random pan in the middle and spread at 0, both sides
  have the samples of the mono asd.4op before
- ✅ Unison: 1 to 8 copies of each note, up to 100 cents from the lowest to the highest,
  spread between left and right. Each copy starts at a random point of its own, so a note is wide from
  its first moment: with four or more, the correlation of left and right is under 0.2. Neither side is
  sharp, flat or louder, and a note is about as loud with any number of copies. The copies share the
  note's envelopes, LFO and voice, and have their own phases, feedback and filter. A new number is for
  the notes after it; detune and width move while a note sounds, by any source
- ✅ Unison with a fixed start, off in a new sound: each copy starts at a point of its own that is the same
  on every note, so the same key is as loud and has the same colour each time. The points are apart, so a
  note is still wide from its first moment. An operator that runs free goes on running free, and random
  pan, noise and an LFO that runs free still differ from note to note. For the notes after it is turned on.
  Its switch is on the global page, over the knobs of the unison, and is grey while there is one copy
- ✅ Tone: tilts the whole sound around 1 kHz, up to 6 dB less lows and more highs or the other way
- ✅ Soft Top, off in a new sound: rounds off the highest partials of the waves before the filter, by 2 dB
  at 14.6 kHz and 6 at 18.6, the same at every sample rate. Noise passes as it is. Its switch is
  beside the title of the global page
- ✅ Pan, pan by key (from middle C) and random pan for each note · ✅ volume, up to +6 dB · ✅ Time
- ✅ Volume by velocity, beside the volume: at 100 %, as in a new sound, half the velocity is half the
  height; at 50 % it takes half as many decibels, and at 0 % every note is as loud as the hardest
- ⬜ Anti-aliasing and interpolation quality switches

## Modulation
- ✅ Every voice adds up what moves it and glides there; pitch, levels, feedback, FM depth,
  volume, filter cutoff, resonance, the pitch envelope's amount, the LFO's rate and amount, and the
  detune and width of unison can be moved
- ✅ The volume moves by a share of itself, so an amount is as many decibels at any setting of the
  knob: −100 % is silence and +100 % twice the height
- ✅ A sound plays by the rules it was made with. The clean drive, the clean FM of waves, the volume
  that moves by a share, ratios that are moved past ×16, and times up to 60 s are for sounds made since
  0.1.0. A sound saved by 0.1.0 keeps the ways of 0.1.0, its times up to 20 s too, and plays as it did
  there, also after it is edited and saved again. New sounds open in 0.1.0 too, which plays them by its
  own rules: an amount to the volume does more or less there, times above 1.25 s are shorter, and what is
  set beyond its limits stops at them
- ✅ Velocity, key, aftertouch (of a key or of the whole keyboard), pitch bend and mod wheel, each
  to two targets with amounts from −100 to +100 %. Bend and mod wheel do nothing without a target; in a
  new sound the bend has the pitch, and the mod wheel none
- 🟡 Targets: operator pitches (fixed frequencies too) and levels, feedback, FM depth, volume,
  filter cutoff, resonance, pitch envelope amount, LFO rate and amount, unison detune and width, saturation;
  ⬜ crossfades, filter morph and drive, filter envelope amount, shaper drive, pan, Tone, Time

## Interface and formats
- ✅ asd.4op's own screen, as large as you like from 75 to 300 %: every parameter by
  dragging, with the mouse wheel, or typed as a number with its unit, with a point or a comma before the
  decimals; "1k" is 1 kHz
- ✅ A double-click on a knob's dial, or on a slider, puts it back where it stands in a new asd.4op,
  as one change for the host; on its number it types. On a point of an envelope it puts back what the
  point moves. An operator in the graph only gets selected, since going back would silence some
- ✅ The screen follows the host's automation and the loaded project, and opens again on the
  operator and page it was left on, its wave included
- ✅ The sheets of algorithms, presets and targets go back to the page they were opened on, also with
  Esc, which reaches the host only when there is nothing to close. Dragging an operator's level in
  the graph stays on the page; a click opens the operator
- ✅ Presets: save, load and delete sounds by name, step through them with arrows, marked as changed
  when a value or a drawn level is; the project remembers the name. One file for each, in
  `asd.4op/presets` in the user's data folder, so sharing one
  means sending its file. Names are shown in Latin letters only: the font
  has no others
- ✅ Factory sounds, built into the plugin and listed among the user's own, whose names are brighter.
  They cannot be saved over or deleted; a preset of the user with the same name takes their
  place. There are 87
- ✅ Picking a sound on the list of presets loads it, closes the list and goes back to the page it was
  opened from. The name in the top bar opens it again, in the same category at the current preset,
  and closes it, as Esc does. A preset that cannot be loaded leaves it open, with the reason. The
  arrows in the top bar try one preset after the other without the list. The first tile of "all",
  "new sound", is the sound of a new asd.4op
- ✅ "back to my changes" stands in the top bar after a preset or the new sound has replaced a sound
  with changes, and brings that back whole: every value, the drawn waves, the preset's name and the
  mark. It stays while other presets are tried and when the window is closed, until the next edit on
  the screen. A project that the host loads, also to undo, takes it away; values that the host
  moves do not
- ✅ A search on the preset page, always among all presets: each letter leaves the names that have
  every word typed, in any order and whatever the case, those that start with the text first. Enter
  loads the first, which ends the search and gives the keyboard back; Esc empties the search, which
  goes back to where the user was, and an empty one closes the list. Nothing typed or pressed there
  saves or deletes; the arrows in the top bar still go through all presets
- ✅ The list of presets opens with an overview of categories: "all", "mine" with the presets of the user
  once there is one, and one for each kind of factory sound, which is the first word of its name
  (bass, brass, chord, clap, crash, fm, fx, hat, keys, kick, lead, pad, perc, pluck, ride, snare,
  strings, wind). The one that the current preset is in is lit. A click on one shows its presets, and
  a click on the title above them goes back. A preset of the user whose name starts with a kind,
  whatever the case, stands there too. Nothing about it is saved in a preset or a project. The overview
  comes first in each window; after that the list opens where it was left
- ✅ "save" in the top bar, on every page, opens a small panel with the name to save under, "replace"
  when a preset has it, and "delete" for the current one. Esc or a click elsewhere closes it and
  changes nothing
- ✅ Ten accent colours, behind the logo. Colour, window size and whether the keyboard is shown are
  remembered for all of asd.4op, outside the project
- 🟡 The version stands under those colours, with a link to the downloads on asd303.dev beside it, which a
  click opens in the browser. If no browser can be opened, the address stands there to type; on Windows
  only if the system's program for it does not start. asd.4op itself never uses the network and does not
  update itself. Not yet tried by hand on any system
- ✅ A keyboard along the bottom, hidden until the small keyboard in the top bar is clicked. Played
  with the mouse: further down on a key is louder, and a drag goes from key to key like overlapping
  notes, so it glides and plays legato. Four octaves, with buttons to move them up and down; a dot
  is on middle C. The keys that are down light up, also those that the host plays. Beside it are
  the pitch bend wheel, which springs back, and the mod wheel, which stays (a double-click puts it
  back). They are the same wheels as those of a controller: they follow it, and the last one moved
  counts. Their way is grey while nothing in the matrix makes them heard. A key held here and in the
  host sounds until both let go; hiding the keyboard, closing the window or leaving it with the
  pointer lets go. The window gets higher for it; in a host that does not allow that, the whole
  screen gets a little smaller instead
- ⬜ What is played on it reaches the host, to be recorded: for now it is heard only
- ✅ The graph of the operators shows what the sound does now: a wire is as wide as its modulator is
  strong, and dark while nothing is heard of it, because an operator is off, at level 0 or leads
  nowhere. An operator with feedback has a small loop. The way to the output is lime only for an
  operator that is heard, and the output line only while one is. A level of 0 that a source can raise
  counts as heard
- ✅ A source that does nothing where it is set to is grey, on the matrix and the LFO page, with the
  reason after the target: off, not heard, at its limit, too little for the next whole ratio, one
  voice, fixed, in sync, or noise. The engine's own rules say so. Choosing a target switches nothing on
- ✅ The LFO's rate, phase, fade-in and steps are grey while nothing is heard of it, and so is the filter's
  envelope while its amount is 0 %
- ✅ A small glow on what sounds: the selected operator, the line of its envelope, of the filter
  or of the wave, and the output
- 🟡 The computer's keyboard stays with the host, for playing notes, except while something is typed:
  a number, a search from the click into its field, or a name for as long as the panel to save is open. On
  Linux a key held with the pointer over the window is a single press for the host, without repeats. On
  Windows the user has to click elsewhere afterwards to give it back, and until then the host gets no
  keys at all: the window library can take the keyboard there, but not return it
- 🟡 Tried by hand on Linux, and in GarageBand on a Mac. There, a small test host also opens the window, turns a knob and takes
  pictures of it. The Windows version is not tested in a DAW, and its window has not been opened yet
- ✅ CLAP · 🟡 VST3 (passes the VST3 validator on Linux and Windows; not yet tried by hand in a host) ·
  🟡 AU (passes `auval`, on macOS 15; plays in GarageBand) · ⬜ stand-alone
- 🟡 Downloads, a zip for each system and format, with the steps to install it and the
  licences of everything inside: Windows 10 or later (CLAP, VST3; 64-bit Intel and AMD), macOS 14 or
  later (CLAP, VST3, AU; Apple and Intel) and Linux with glibc 2.35 or later (CLAP, VST3; 64-bit Intel
  and AMD). A version's tag makes a draft of its GitHub release. Nothing is signed with a paid
  account, so Windows and macOS warn about it
- 🟡 A browser version: the same engine, screen and factory sounds in a web page, played with the mouse, the
  computer's keys, a MIDI keyboard where the browser allows it, or fingers on a phone, which has an upright
  screen of its own. Checked by a program in Chromium and Firefox; not yet tried in Safari. It cannot save
  sounds
- ✅ On Windows, settings and presets are in `%APPDATA%\asd.4op`

## Developer tools (not shipped)
- ✅ `asd4op-lab render`: an asd.4op sound (new, a preset file or a project's state, changed by
  parameter names) played with notes at a tempo into a WAV file, with the same samples as the plugin in a host
- ✅ `asd4op-lab analyse`: the tempo and beats of a WAV file, its kick (pitch over time, drop, length,
  level, energy by band) and the bass between the kicks (where in the beat, pitch, length, level,
  harmonics), in a few lines; a longer report on request. A kick whose tail is under the bass and a
  bass held into the next kick are measured; where the kick or the bass cannot be
  measured, the summary says why
- ✅ `asd4op-lab compare`: two WAV files on those numbers, as the same or different
