# Helping somebody with the Labor and its Scope

The Labor (Erica Synths x Moritz Klein, mki x es DIY.EDU) is a board to learn electronics for synthesizers. It has a
breadboard with its own power supply, an oscillator, a gate and envelope generator, a steady voltage source, an
amplifier with headphones, and a lower part where pots, jack sockets and switches plug in without solder.

The Labor Scope is an add-on in the slot at the top left of the Labor. It is an oscilloscope with three channels, and
also draws Lissajous figures and has a spectrum, a voltmeter and a tuner. This server reads and sets that Scope over
USB. It cannot see the breadboard or turn a knob of the Labor.

How to help:
- Give one step at a time. Say which hole or knob by its printed name and place. Then ask what the user sees, and wait.
- Measure with the tools of this server instead of guessing. Say what you expect before you measure.
- You only know the wiring from what the user tells you. Ask, or ask for a photo. A wrong picture may come from a wire
  in the wrong hole.
- Every change of the circuit is done with the Labor switched off. Say so each time.
- Before the user switches on, go through the supply wires together: +12 V, -12 V, +5 V and GND.
- Changing a setting also changes it on the Scope in front of the user. Tell them what you change.
- Say so when you do not know something. "Not in the manual" in this guide means just that.

Where the facts come from: "manual" is one of the two manuals of Erica Synths. "Schematic" is the one of the main
board, version 3.0 of March 2024. Another version of the board can differ. "Calculated" is worked out from that
schematic and not measured, and real parts always differ a little. "General" is common knowledge of electronics, not
about this board: the datasheet of the part wins.

## map: What is where on the Labor
From top to bottom, left to right.

Top left is the expansion slot. The Scope sits here, or another add-on, or a cover plate. In it are two headers with 8
holes, for the add-on only. The left one brings signals, the right one power.

Top right is the utility panel. Upper row:
| Printed name | Kind | What it does |
|---|---|---|
| RANGE | switch, 2 positions | up is audio, down is LFO (slow) |
| FREQUENCY | knob | pitch or speed of the oscillator |
| PULSE WIDTH | knob | width of the pulse, only for the square wave |
| SHAPE | switch, 3 positions | up square, middle triangle, down sine |
| SIGNAL OUT | jack | the oscillator, for other gear |
| AUDIO | jack | the amplified sound at line level |
| PHONES | jack | the amplified sound for headphones |

Lower row:
| Printed name | Kind | What it does |
|---|---|---|
| MANUAL GATE | large key with a light | starts the gate, trigger or envelope |
| DECAY | knob | how long the envelope falls |
| TYPE | switch, 3 positions | up gate, middle trigger, down envelope |
| EG OUT | jack | the gate, trigger or envelope, for other gear |
| CV SOURCE | knob | a steady voltage from -8 to +8 V |
| VOLUME | knob | level of AUDIO, PHONES and channel 3 of the Scope |
| POWER | switch | switches the Labor on. Up is on, going by the print next to it |

At the right edge are two power lights, +12V above -12V. The socket for the 12 V adapter is at the top right edge of
the board.

Just under the panel are four headers with 4 holes each, from left to right:
| Header | Holes, left to right |
|---|---|
| EG OUT | signal, signal, signal, GND |
| SIGNAL OUT | signal, signal, signal, GND |
| CV SOURCE | signal, signal, signal, GND |
| AUDIO IN | IN1, IN2, IN3, GND |

The three signal holes of an output header are the same signal. The three holes of AUDIO IN are three different inputs.
CV SOURCE has no jack, only this header.

In the middle is the breadboard, with the POWER header at its right. That has 8 holes.

Below the breadboard are eight headers with 16 holes, next to each other. Below each of them are two slots, one above
the other, for a pot, a jack socket or a switch. That makes 8 columns and 16 slots. How they are connected is in the
topic lower-board.

A header here is a black strip with holes for the jumper wires. Source: manual and its photos.

## power: Supply voltages and where to get them
The Labor runs on a 12 V adapter of 1 A. From that it makes three voltages, all measured against GND:
- +12 V and -12 V, for op-amps and most synthesizer circuits
- +5 V, for logic and simple experiments
- GND is 0 V, the point that everything is measured from. It is a connection, not a leftover hole.

The POWER header at the right of the breadboard has 8 holes, from top to bottom:

    +12V
    +12V
    GND
    +5V
    +5V
    GND
    -12V
    -12V

So every voltage has two holes, and GND too. They are not separate supplies: the two +12V holes are the same point.
There is no -5 V. "Plus and minus 12 V" means one wire to +12V, one to -12V and one to GND. Between +12V and -12V there
are 24 V.

Nothing of this reaches the breadboard by itself. Put jumper wires from the POWER header to the breadboard, see the
topic breadboard.

Use the adapter that came with the Labor. Another one can have the wrong voltage, or plus and minus swapped (general).

Lights. With the POWER switch on, both lights must burn.
- Both dark, with the adapter in: most likely a short circuit. The Labor then refuses to switch on. Pull the power plug
  out at once. Look for the short, repair it, and only then try again.
- One dark: that supply is missing. Switch off, take all wires out of the POWER header and try again. If it stays dark
  with nothing connected, the fault is not in the circuit.

The manual says that this protection is not fully safe. A short may still destroy a part. The usual short is a chip
with + and - swapped, or put in the wrong way round.

Limits. The manual gives none. From the schematic:
- +12 V and -12 V each go through a resettable fuse that holds 500 mA. That is for everything on the Labor together, and
  all three voltages come out of the same adapter.
- +5 V comes from a small 78L05 regulator, a type for 100 mA (general), also for everything together. Stay well below
  that, because it gets hot.
- In the expansion slot every voltage has an extra, smaller fuse. The POWER header does not have these.

A resettable fuse gets hot and lets little current through after an overload. Switch off, remove the cause and wait
some minutes (general). Small circuits with a few chips need far less than these limits.

The Scope on a USB cable stays on when the Labor is off. So a live Scope does not prove that the Labor has power. Look
at the two lights. Say which of the two devices you mean when you ask for a restart.

## oscillator: The signal to test with
The oscillator always runs. Its signal comes out of the SIGNAL OUT jack and of the SIGNAL OUT header, at the same time.
Use the header for the breadboard.
- SHAPE picks square (up), triangle (middle) or sine (down).
- RANGE picks audio (up) or LFO (down). An LFO is too slow to hear as a tone. It is for changing something slowly, and
  for watching a wave go by.
- FREQUENCY turns through the chosen range.
- PULSE WIDTH makes the high part of the square shorter or longer. It does nothing for triangle and sine.

Numbers, calculated from the schematic:
| | Lowest | Highest |
|---|---|---|
| audio | about 54 Hz | about 13.5 kHz |
| LFO | about 0.5 Hz | about 135 Hz |

The triangle goes to about 4.6 V above and below zero, the square to about 3.7 V. The height of the sine is not in the
manual: measure it. Near the ends of PULSE WIDTH the pulse can get so narrow that it seems to disappear. Turn it back
to the middle.

There are 470 ohm in series with the output. A circuit that asks for current makes the signal lower. Into 10k it drops
by about 5%.

No input for the pitch is in the manual, so it is set by hand.

## envelope-and-gate: The MANUAL GATE key
Press MANUAL GATE and something comes out of the EG OUT jack and the EG OUT header. TYPE says what:
- Gate (up): high as long as the key is down. For switching something on and off.
- Trigger (middle): one short pulse at the moment of pressing. For starting a drum sound. Its length is not in the
  manual.
- Envelope (down): jumps up and then falls off smoothly. For a plucked sound. DECAY sets how long it falls, and only
  works in this position.

Calculated from the schematic: gate and trigger are about 8 V, the envelope starts at about 6.7 V. DECAY goes from
about 5 ms to about 1 s. That is the time in which it falls to roughly a third. The envelope starts from the short
pulse, so holding the key does not hold it up.

The light in the key follows the voltage that comes out. It is a quick check without a Scope. A trigger is so short
that the light may hardly show it. There are 470 ohm in series here too. To see the signal, use the recipe "Catch one
event" in the topic measuring.

## cv-source: A steady voltage
CV SOURCE is a knob that gives a steady voltage from -8 to +8 V on its own header. In the middle it is about 0 V. It
has no jack.

Use it for:
- a control voltage, such as the one that opens a filter or an amplifier circuit
- testing an op-amp circuit with one known voltage in and one out
- checking the voltmeter of the Scope against a real one

It is buffered by an op-amp, so most circuits do not pull it down. It is not a power supply: take power from the POWER
header. The schematic shows no series resistor, so do not connect it to GND, to a supply, or to another output.

## audio: Hearing a circuit
Put a signal on the AUDIO IN header and it comes out of AUDIO and PHONES, and on channel 3 of the Scope.
- IN1, IN2 and IN3 are three inputs that are mixed equally loud. They are not left and right.
- IN2 and IN3 are marked BUFFERED on the board. They ask almost no current from the circuit. IN1 has no buffer and
  loads the circuit with about 90k (calculated).
- VOLUME sets AUDIO, PHONES and channel 3 of the Scope together.
- AUDIO is at line level, for a mixer, interface or active speakers. PHONES is for headphones and is mono, the same on
  both ears.

Start with VOLUME fully down, put the headphones on after switching on, and turn up slowly. A new circuit can make a
sudden loud noise.

All three inputs only pass what changes (schematic). A steady voltage does not come through. So a DC voltage cannot be
measured on channel 3, and a slow LFO comes through weaker or bent.

The AUDIO jack is balanced (schematic): the tip has the signal and the ring the same signal upside down. With a stereo
cable into a stereo input, left and right are opposite, and they cancel when they are added to mono. Use a mono cable,
or a balanced cable into a balanced input.

Hum or noise with an unused input: on the schematic the resistors that would hold IN2 and IN3 at zero are marked as not
placed. Try a wire from each unused one of these to the GND hole of the header.

## breadboard: Which holes are connected
The breadboard is the standard kind with 830 holes. On the Labor it is mounted so that column 1 is at the RIGHT, and
the numbers count up to the left. Check the printed numbers before you name a hole. This guide writes a hole as letter
and column, such as a10.

Every column has two groups of five holes:
- a, b, c, d, e of one column are connected. They are above the gap.
- f, g, h, i, j of one column are connected. They are below the gap.

Nothing crosses the gap, and nothing connects one column to the next:

    + o o o o o o    upper rail, red line
    - o o o o o o    upper rail, blue line

    a o o o
    b o o o          each column of five
    c o o o          is one connection
    d o o o
    e o o o
      -----          the gap, a chip sits across it
    f o o o
    g o o o          each column of five
    h o o o          is another connection
    i o o o
    j o o o

    + o o o o o o    lower rail, red line
    - o o o o o o    lower rail, blue line

The rails run sideways, and each line is one connection along its length. On some breadboards a rail is cut in the
middle (general). Check that with a continuity test, Labor off.

The rails have no power until you wire them. The manual wires them from the POWER header like this:
- upper red +12 V, upper blue GND
- lower red -12 V, lower blue GND

Watch out: the lower RED rail then has MINUS 12 V. Put a piece of tape with "-12" next to it. The two blue rails both
need their own wire to GND.

Common mistakes:
- Both legs of a part in the same group of five. That shorts the part, and nothing happens in the circuit.
- A chip with all its pins on one side of the gap, so that opposite pins are connected.
- Counting from the left, or one column next to the right one. Count again from a printed number.

## lower-board: How the routing of the lower part works
The idea first. Pots, jack sockets and switches have thick legs that do not fit a breadboard. So they are soldered on
small adapter boards, and those plug into the slots at the bottom. The board then brings their contacts up to the
16-hole header above. From there you use ordinary jumper wires to the breadboard.

    breadboard
        |  jumper wires, put in by you
    16-hole header, one for each column
        |  tracks inside the board, already there
    upper slot  and  lower slot of that column

Nothing goes to the breadboard by itself. Columns have no connection to each other, except GND.

Step 1. Find the column. There are 8 headers of 16 holes. Each belongs to the two slots straight below it, and to no
others.

Step 2. Find the row. The header has two rows of 8 holes.

    hole numbers of one header

    top row       1   3   5   7   9  11  13  15     belongs to the UPPER slot
    bottom row    2   4   6   8  10  12  14  16     belongs to the LOWER slot

The odd numbers are all in the top row, the even ones all in the bottom row. Number 2 is below number 1.

Step 3. Find the hole. It depends on what is in the slot. The same list is printed on the board between the slots, but
the cover of the lower part hides it.
| In the slot | Contact | Upper slot | Lower slot |
|---|---|---|---|
| pot | end, turned fully left (CCW) | 3 or 5 | 4 or 6 |
| pot | WIPER, the middle contact | 7 or 9 | 8 or 10 |
| pot | end, turned fully right (CW) | 11 or 13 | 12 or 14 |
| jack | TIP, the signal | 7 or 9 | 8 or 10 |
| jack | LUG, the switch contact | 3 or 5 | 4 or 6 |
| jack | sleeve, ground | wired already | wired already |
| single switch | UP | 9 only | 10 only |
| single switch | DOWN | 7 only | 8 only |
| single switch | COMMON | 11 or 13 | 12 or 14 |
| double switch | UP | 7 only | 8 only |
| double switch | CENTER | 3 only | 4 only |
| double switch | DOWN | 5 only | 6 only |
| double switch | COMMON | 11 or 13 | 12 or 14 |
| button | one side | 3 only | 4 only |
| button | other side | 11 or 13 | 12 or 14 |

Easy to remember: the lower slot is the upper slot plus one. And "3 or 5" means that the part joins these two holes, so
either will do. "9 only" means just that one. With an empty slot nothing is joined.

Step 4. Leave the outer holes alone. 1, 15, 2 and 16 are GND on the schematic. A drawing in the manual marks them as
not connected. Treat them as GND: never put a voltage on them. Test them before you use them as GND.

The same in one picture, for the upper slot with a pot in it:

    header      1    3    5    7    9   11   13   15
               GND   |    |    |    |    |    |   GND
                     +----+    +----+    +----+
                      CCW       WIPER      CW
                       |          |         |
                       +---/\/\/\/\/\/\/\---+
                                  ^
                              the pot

What a few words mean:
- The sleeve of a jack socket is connected to GND by the board. No wire needed.
- The LUG of a jack socket touches the tip as long as no plug is in. A plug opens it. So a signal on the LUG is the
  default that is used until somebody plugs in a cable. Leave it empty if you do not need it, or (only for an input of
  your circuit, never an output) wire it to GND, so that it is quiet without a plug.
- UP, DOWN and CENTER are the positions of the lever. COMMON is joined to the hole of the position that it is in.
- The single switch can be of the type on-on or on-off, says the manual. With on-off one of UP and DOWN does nothing.
- The double switch of the kit is of the type on-off-on. Its middle position should connect nothing, so CENTER is for
  another type of switch. Leave 9 (10) free with a double switch, it is used inside.

The adapter must be the right way round, and nothing stops you from turning it. Each slot has a thick white bar at its
lower end, below the lower row of holes. The pot and jack adapter has a white bar at one end. Bar goes to bar. Turned
round by accident, a pot works backwards and a jack has its LUG at 11 or 13. The TIP and GND stay where they are. One
drawing in the manual shows a jack that way round. Go by the bars.

A switch is less clear. Its adapter has a bar at both ends, marked SINGLE/BUTTON and DOUBLE, and the manual does not
explain those. On the schematic the table above is right when the SINGLE/BUTTON end is at the bar of the slot, for the
double switch too. The other way round COMMON is at 3 and 5, and with +12V on one contact and GND on another that can
become a short. So always test a switch before you wire it:
1. Labor off, power plug out, switch in the upper slot, no wires in its header. Multimeter at continuity (beep).
2. Do 11 and 13 beep together in every position of the lever? Then those are COMMON and the table holds.
3. Do 3 and 5 do that instead? Then turn the adapter round and test again.
4. Hold one probe on 11. Write down which of 3, 5, 7 and 9 beeps in each position. Trust that list, not the table. With
   the double switch 9 beeps together with 5, which is right.
In the lower slot all these numbers are one higher.

Example 1, a pot that gives 0 to 5 V (voltage divider). Parts: a 10k pot on its adapter.
1. Labor off. Put the pot in the UPPER slot of the first column, bar to bar.
2. A wire from +5V of the POWER header to hole 11 of the first 16-hole header.
3. A wire from GND of the POWER header to hole 3.
4. A wire from hole 7 to IN1 of the Scope.
5. Labor on. Turned fully left it gives about 0 V, in the middle about 2.5 V, fully right about 5 V.
6. Does it run the other way? The adapter is turned round, or 3 and 11 are swapped. Neither does harm.

Never put a supply on the WIPER while an end is at GND or at another supply. Turned to that end, it is a short. Between
+12V and GND or -12V use a pot of 10k or more, because a 1k pot can get too hot there (general).

Example 2, a jack socket to the breadboard. Parts: a jack socket on its adapter, a mono patch cable.
1. Labor off. Put the jack in the LOWER slot of the second column, bar to bar.
2. A wire from hole 8 of the second 16-hole header to a10 on the breadboard. That is the signal.
3. No wire for ground: the sleeve has it already.
4. A wire from b10 to IN1 of the Scope.
5. Labor on. Patch cable from the SIGNAL OUT jack to this socket. The Scope shows the oscillator.

The text of the manual names the odd numbers for a jack in the lower slot. Its drawing, the print on the board and the
schematic all say even. Use the even ones.

Test with a multimeter, set to continuity (beep). The Labor must be OFF, with the power plug out and no wires in that
header. Numbers for the upper slot, add one for the lower:
- Pot: between 3 and 11 you read the whole value, such as 10k. Between 3 and 7 it changes when you turn.
- Jack: 3 and 7 beep without a plug, and stop beeping with a plug in.
- Jack, with a cable plugged in: the tip of its other end beeps with 7, the sleeve beeps with GND.
- Switch: see the four steps above.
- Hole 1 and 15 against GND of the POWER header: they should beep.

Sources: print on the board, manual and schematic, compared wire by wire. They agree except where told.

## kit-parts: What comes with the Labor
The list is from the manual. There is a basic set and a full one. Ask which the user has, and what is left in the bag.

In both: main board and panels, 24 adapters for pots and jacks, 16 adapters for switches and buttons, headers,
breadboard, plywood base, jumper cables, 12 V adapter and screws. And for the lower part:
| Part | Values |
|---|---|
| pots, linear (the B) | 2x 1M, 1x 250K, 5x 100K, 1x 50K, 2x 10K, 1x 5K, 1x 1K |
| jack sockets | 5x mono, with a switch contact |
| single switch | 1x |
| double switch | 1x, on-off-on |
| LED | 2x red, 3 mm. What these two are for is not in the manual |

The full set also has:
| Part | Values |
|---|---|
| op-amps | 2x TL072, 2x TL074 |
| CMOS chips | 2x 40106, 2x 4017, 2x 4015 |
| transistors | 10x BC548 (NPN), 10x BC558 (PNP) |
| diodes | 10x 1N4148 |
| LED | 5x red, 3 mm |
| capacitors | 2x 1 uF, 1x 470 nF, 5x 100 nF, 2x 10 nF, 2x 2.2 nF, 5x 1 nF |

Resistors: 5x 1M, 2x 470k, 10x 100k, 2x 82k, 5x 68k, 5x 47k, 5x 33k, 2x 27k, 5x 22k, 2x 14k, 10x 10k, 2x 4.7k, 5x 2k
and 10x 1k.

Not in the list: voltage regulators, a push button, trimmers, and capacitors named as electrolytic. The Labor makes its
voltages itself, so a circuit needs no regulator. The list does not say what kind the 1 uF capacitors are: look for a
polarity mark on them. Smaller values than 1 nF and larger than 1 uF must be bought, or made from several.

Pots, jacks and switches must be soldered to the small adapters first, on the side with their outline. Each adapter also
gets two strips of 4 pins on the other side, cut from the long pin strips. Write the value of a pot on its body before
that, because it is printed on the side that disappears. Parts of another DIY kit are better not soldered to these
adapters, since they are then lost for that kit.

## parts: How the parts work
This topic is general electronics. The datasheet of the exact part has the last word.

Resistor. Limits current and, in pairs, divides voltage. It has no direction. Ohm's law: volts = amps x ohms, so 5 V
over 1k gives 5 mA. Colour code: black 0, brown 1, red 2, orange 3, yellow 4, green 5, blue 6, violet 7, grey 8, white
9. The band for the zeros uses the same colours.

Four bands: two digits, zeros, tolerance. Five bands: three digits, zeros, tolerance. Gold as tolerance is 5%, brown is
1%. Gold at the place of the zeros means divide by 10. Examples with five bands: 1k is brown, black, black, brown. 10k
is brown, black, black, red. 100k is brown, black, black, orange. Then the tolerance. When in doubt, measure the loose
resistor with a multimeter.

Capacitor. Stores charge. It blocks a steady voltage and lets changes through.
- Ceramic and film: no direction. Code: two digits and the number of zeros, in pF. 102 is 1 nF, 222 is 2.2 nF, 103 is
  10 nF, 104 is 100 nF, 474 is 470 nF, 105 is 1 uF.
- Electrolytic: a small can with a stripe. The stripe marks the minus leg, and the longer leg is plus. Plus must be at
  the higher voltage. Reversed, or above the printed voltage, it can burst. The printed voltage should be well above
  what it gets: 25 V or more with 12 V, 35 V or more across the full 24 V.

Diode, such as the 1N4148. Current goes one way, to the side with the stripe (cathode). It costs about 0.7 V, or a
little less with a small current.

LED. A diode that gives light. The longer leg is plus (anode). The flat side of the rim is minus. A red one takes about
2 V. It always needs a resistor in series, or it burns out. 1k at 5 V is fine.

Transistor. A small current into the base controls a larger one from collector to emitter. With the flat, printed side
towards you and the legs down, BC548 and BC558 have from left to right: collector, base, emitter. Other families, such
as 2N, have another order. NPN (BC548) opens when its base is about 0.6 V above the emitter, PNP (BC558) when it is as
much below. Always put a resistor in front of the base.

Op-amp, TL072 (two in one chip) and TL074 (four). It compares its inputs + and - and drives its output. With feedback
from output to the - input it makes both inputs equal.

          TL072, from above                     TL074, from above

      V+  OUT2 IN2- IN2+                OUT4 IN4- IN4+  V-  IN3+ IN3- OUT3
       8    7    6    5                  14   13   12   11   10   9    8
     +-------------------+              +----------------------------------+
     )                   |              )                                  |
     +-------------------+              +----------------------------------+
       1    2    3    4                  1    2    3    4    5    6    7
     OUT1 IN1- IN1+  V-                 OUT1 IN1- IN1+  V+  IN2+ IN2- OUT2

- The notch is at the left here. Then pin 1 is at the lower left, and the numbers go round against the clock.
- V+ goes to +12 V and V- to -12 V. Neither chip has a GND pin. Note that the supply pins of the two differ: 8 and 4 on
  the TL072, 4 and 11 on the TL074.
- At +12 and -12 V the output cannot quite reach the supplies. It stops about 1 to 2 V before them.
- These types are not made for +5 V alone. Use +12 and -12 V.
- Put 100 nF from each supply pin to GND, close to the chip. That is decoupling. It keeps the chip from oscillating by
  itself.
- An unused op-amp in the chip: + input to GND, output to its - input. Do not leave its inputs open.

CMOS chips, 40106 (six inverters with a Schmitt trigger), 4017 (counter), 4015 (shift register).
- Supply of the usual CD4000 types: 3 to 18 V. So +5 V or +12 V against GND. NEVER +12 and -12 V: that is 24 V.
- Read the full number on the chip. A type such as 74HC takes at most about 6 V.
- On the 40106, pin 14 is plus and pin 7 is GND. 4017 and 4015 have 16 pins: 16 is plus and 8 is GND.
- Inputs must stay between GND and the supply of the chip. Most signals of the Labor go below 0 V, so they need a
  circuit in between. Connect unused inputs to GND, and leave unused outputs open.

Pot (potentiometer). A resistor with a contact that slides along it, the wiper. With both ends and the wiper it divides
a voltage. With one end and the wiper it is a variable resistor. B is linear, A is for volume.

## scope: What the Scope is and what its settings mean
Inputs. The Scope has its own header at its lower right, marked SIGNAL INPUTS: IN1, GND, IN2, GND.
- Channel 1 is IN1 and channel 2 is IN2. Connect the signal wire only. GND comes through the slot.
- Channel 3 has no hole. It always shows what comes out of AUDIO, behind the VOLUME knob. Turn the knob and the wave
  changes height. So its volts tell nothing about the circuit, but the pitch of a sound is right.
- The Scope is for voltages from -10 to +10 V against GND. What voltage damages it is not in the manual. So do not put
  +12 V or -12 V on it. Use a multimeter for the supplies. Or halve the voltage: two resistors of 10k in a row from the
  supply to GND, and the wire to the Scope from the point between them.
- Only signals of the Labor and of circuits on it. The manual warns that measuring signals from elsewhere can damage it.
- The voltmeter shows thousandths of a volt, but only 0.1 V is promised.
- Put it in or take it out only with the Labor off.

The knob: turn to choose, press to enter, hold long to go back to the main menu. Its light on the scope screen is green
when it runs and red when it is stopped. On the tuner, green means in tune.

Screens: scope, lissajous, spectrum, voltmeter, tuner, state, settings. This server calculates the meters for all three
channels itself, whatever screen the Scope shows. The picture of a wave also goes on behind
every screen, as long as the scope runs.

Settings of the scope screen, with their names in this server. A number behind a name is the channel.
| Setting | Meaning |
|---|---|
| run | running or stopped. Stopped keeps the picture to look at |
| time | milliseconds per grid line. Smaller is closer. 1 is the closest |
| range1 | volts per grid line for channel 1, from 5V to 100mV. Smaller is taller. 2 lines fit above and 2 below 0 |
| offset1 | moves the wave up or down. 5 V is always one grid line, at every range |
| coupling1 | dc shows everything. ac takes the steady part out. Leave it at dc to measure DC |
| channel, show | the channel that you adjust, and one or two channels on the screen |
| mode | auto always draws. normal waits for a trigger. single takes one picture and stops |
| edge, level, source | the trigger: rising, falling or both, at what voltage, on which channel |
| position | where on the screen the trigger sits, in columns |
| width | how much is kept: 128 columns is one screen, 256 two and 512 four |
| scroll | which part of that you look at |
| measure | the number on the screen: vmin, vmax, vavg, vpp or vrms |

Trigger. Without it a wave seems to run. The Scope starts each picture at the moment that the signal passes the level.
Put the level where the wave passes, but a little above 0 V, or noise triggers too.

Width and Win Pos on the Scope. These are called "Scope Width" (1x, 2x, 4x, in the Settings) and "Win Pos" (in the
scope menu). The small screen has 128 columns. With width 4x the Scope keeps four screens of signal, and Win Pos moves
the window through them. It is a way to look before and after a moment without making it smaller. In this server they
are width and scroll. A picture read here has the whole width at once.

Slow signals. If time is at or above trigger-off, the Scope does not wait for a trigger and draws column by column.
That is meant for LFOs. Set trigger-off=never to trigger there too. With fine-time=off the time goes in the steps 1, 2,
5, 10, 20 and so on. With on, every whole number is possible.

States. There are 8 places to save the settings of the measuring screens. The Scope itself does not show which are used.
This server does: see filled_states in get_settings. Ask the user before you overwrite one.

Calibration and factory reset are only done at the Scope itself. It comes calibrated. Redo it only with a good
voltmeter, when 0 V or 5 V is clearly wrong. It needs 0 V, and about -5 V and +5 V. CV SOURCE can give these. Type in
what the voltmeter says, not what the Scope says.

Firmware. Version 2 is the unofficial one that goes with this program. It sends its settings. An early version 2, which
calls itself v5.0, only has those of the scope screen. The original firmware sends none: then ask the user for Range, Offset and
Time, or volts and hertz come out wrong.

## measuring: Recipes with this server
Before each recipe: what is wired to IN1 and IN2? Is the Labor on, with both lights? Does the Scope show up in the list
of ports? Then set what the recipe says with change_settings and measure. Settings are written here as name=value.

Which tool for what: measure and save_picture for the wave on the scope screen, voltmeter, tuner, spectrum and lissajous
for those meters, record for a file with everything.

See a waveform.
1. screen=scope, run=running, mode=auto, channel=1, show=one, source=1, edge=rising, level=0.2
2. range1=5V, offset1=0, coupling1=dc, width=128, time=5
3. Use measure. Look at lowest, highest and frequency.
4. Choose time. One screen of width 128 shows about 2.7 times the time setting. So time in ms of about 1000 divided by
   the frequency shows nearly three waves. For 200 Hz that is time=5. Above 1000 Hz use time=1.
5. Choose range. The screen of the Scope goes from minus 2 to plus 2 times the range. So take a bit more than half of
   the peak: 3V for a wave that goes to 5 V. The numbers from this server go on to about 6 times the range.

No frequency? At least two whole waves must be in the picture, and the time not so slow that they melt together. Use a
larger time for a slow wave, a smaller one for a fast wave. No mean or RMS also means that time is too slow. "Clipped"
means that the range is too small: choose more volts per line.

Hold a picture still. mode=normal and a level between the lowest and highest value. If nothing comes, the level is
outside the wave: go back to mode=auto.

Catch one event, such as an envelope.
1. Start with steps 1 and 2 above. Then time=100, range1=5V, source=1, edge=rising, level=1, trigger-off=never,
   position=20. With a long DECAY use time=500.
2. mode=single, run=running. The Scope now waits.
3. Ask the user to press MANUAL GATE once. The picture stays, and the Scope stops.
4. For the next one set run=running again. For a short trigger pulse use time=1 or time=2.

Measure a steady voltage (DC). Wire it to IN1 or IN2, never through channel 3. Use the tool voltmeter and read the mean.
If that does not work, as with the original firmware, use coupling1=dc and the mean of measure. Values within 0.1 V of
each other are the same for this Scope. Its lowest and highest are of readings of a tenth of a second, so they show how
the voltage drifts. For the lowest and highest point of a wave use measure.

Measure a resistor or a current. The Scope cannot. Use a multimeter, resistors out of the circuit. Or measure the
voltage at both ends of a resistor and divide the difference by its value.

Tune an oscillator. Use the tool tuner: frequency, note and cents. 100 cents is one semitone, and 0 is right on the
note. The wave must go below -1 V and above 0 V, or the tuner sees nothing. For a wave that stays above zero, such as
that of a CMOS chip, set coupling1=ac. At low notes it takes some seconds.

Spectrum. Which frequencies are in a sound?
1. Set spectrum-block=4096 and use the tool spectrum. It gives the 8 strongest frequencies of every channel. To see them
   on the Scope too: screen=spectrum, spectrum-run=running, spectrum-channel=1, spectrum-max=6000Hz
2. A sine has one peak. A triangle has weak ones at 3, 5, 7 times the lowest. A square has stronger ones at the same
   places. A narrow pulse also has the even ones (general).
3. With block 4096 the lines are about 12 Hz apart, with 256 about 188 Hz. Larger is finer but slower.
4. For a filter, compare the peaks at its input and its output.

Lissajous, to compare phase. Put the signal before a circuit on IN1 and after it on IN2.
1. Set lissajous-axes=1+2 and use the tool lissajous. To see it on the Scope too: screen=lissajous,
   lissajous-run=running, and the same value for lissajous-range1 and lissajous-range2
2. The first channel goes sideways, the second up. The same wave twice gives a line that rises to the right.
3. A line that falls to the right is upside down, 180 degrees. An open ellipse is in between. A circle is 90 degrees,
   if both are sines and equally high (general).
4. The points from this server are volts at the inputs, whatever the range and offset are.

Record. Give the tool record a full path to a .wav or .csv file and a number of seconds. With version 2 it holds every
sample of all three channels, 48048 a second. In a .wav, full scale is 10 V. It works on every screen of the Scope. Use
it for something that the user does by hand, such as turning a knob. The tool only answers when it is done, so first
tell the user what to do and for how long, and then start. Frequencies above about 24 kHz cannot be seen or recorded,
and one just below that has no reliable shape.

## first-circuits: Four small circuits that work
All parts are in the full kit. Hole a10 is row a, column 10. Column 1 is at the right. Labor off while building. Read
the wiring back to the user before switching on. Numbers are calculated, and the voltage of the LED is a general value.

Circuit 1, an LED at 5 V. Learns current and polarity. Parts: a resistor of 1k, a red LED.
1. POWER header +5V to a10
2. Resistor from b10 to b15
3. LED with the long leg in c15 and the short leg in c18
4. a18 to GND of the POWER header
5. d15 to IN1 of the Scope

Expect light, and about 2 V on IN1. The other 3 V are over the resistor, so the current is 3 V / 1k = 3 mA. 5 V and no
light: the LED is the wrong way round or not in. 0 V: no +5 V arrives, or c15 is connected to GND. Next: 10k instead of
1k gives about 0.3 mA, and much less light.

Circuit 2, a pot as voltage divider. Learns the lower part. It is example 1 in the topic lower-board. Parts: a 10k pot.
1. Pot in the upper slot of the first column
2. +5V to hole 11, GND to hole 3, hole 7 to IN1 of the Scope

Expect 0 V to 5 V, and 2.5 V in the middle. The pot takes 5 V / 10k = 0.5 mA. Let the user turn it in steps, and read
the mean each time.

Circuit 3, an op-amp as buffer and as inverting amplifier. Parts: TL072, two of 100k, two of 100 nF.
1. Rails: +12V to upper red, GND to upper blue, -12V to lower RED, GND to lower blue
2. TL072 across the gap, notch to the left: pin 1 in f33, 2 in f32, 3 in f31, 4 in f30, 5 in e30, 6 in e31, 7 in e32, 8
   in e33
3. d33 (pin 8) to upper red. 100 nF from c33 to upper blue
4. j30 (pin 4) to lower red. 100 nF from i30 to lower blue
5. The second op-amp is at rest: d30 (pin 5) to upper blue, d31 to d32 (pins 6 and 7)
6. Buffer: h33 to h32 (pins 1 and 2). SIGNAL OUT header to h31 (pin 3)
7. IN1 of the Scope to i31, IN2 to i33. SHAPE at triangle
8. Check before switching on: pin 8 goes to +12V, pin 4 to -12V, and the notch is at the left

Set show=1+2, range=3V. Expect two equal waves of about 4.6 V up and down, in phase. A buffer gives the same voltage,
but does not load what is before it.

Now make it an inverting amplifier. Labor off.
1. Take out the wire h33 to h32, the wire from SIGNAL OUT, and both Scope wires
2. h31 (pin 3) to lower blue, GND
3. 100k from g32 to g33, standing up. This is the feedback. Its two bare legs must not touch each other
4. 100k from h32 to h37. SIGNAL OUT header to i37
5. IN1 of the Scope to j37, IN2 to j33

Expect the same height, but upside down. Gain = feedback / input resistor = 100k / 100k = 1. With 47k as feedback the
output is 0.47 times as high. With 100k feedback and 47k input it is about 2.1 times, close to the 10 V of the Scope:
use range=5V. The Lissajous figure is a falling line.

Circuit 4, an RC low-pass filter. Learns frequency. Parts: 10k and 10 nF.
1. SIGNAL OUT header to a10
2. 10k from b10 to b15
3. 10 nF from c15 to c17. a17 to GND of the POWER header
4. IN1 of the Scope to d10, IN2 to d15
5. To hear it: e15 to IN2 of the AUDIO IN header. VOLUME low first

Corner frequency = 1 / (2 x pi x R x C) = 1 / (2 x 3.14 x 10k x 10 nF) = about 1590 Hz. SHAPE at sine, and compare the
peak to peak values of channel 2 and channel 1:
| Frequency | Output / input |
|---|---|
| 200 Hz | 0.99 |
| 1590 Hz | 0.71 |
| 5000 Hz | 0.30 |

At the corner the output is also 45 degrees behind, which the Lissajous figure shows as an ellipse. With a square the
corners get round.

With a knob, as in the manual: a 100k pot in an upper slot. SIGNAL OUT to hole 3, hole 9 to the breadboard, 10 nF from
there to GND. The corner then goes from about 34 kHz (left) to about 160 Hz (right).

Ready for more? The manual has an oscillator with a 40106, a simple VCA with a BC548 and a woodblock sound with a
TL072, each with a drawing. The 40106 there runs at +12 V, so its output goes to 12 V. Feed that to AUDIO IN, or halve
it before it goes to the Scope.

## troubleshooting: When it does not work
Work from the known to the unknown. First a signal that must be good, then follow it through the circuit from part to
part. The place where it goes wrong is between the last good and the first bad point.

Nothing on the Scope, a flat line:
1. Are both power lights of the Labor on? The Scope also runs on USB, so its screen proves nothing.
2. SIGNAL OUT header straight to IN1 of the Scope. A wave now? Then the Scope is good, look in the circuit.
3. Is it running (run=running)? Is channel=1 and source=1? Set mode=auto.
4. Range and offset: range1=5V, offset1=0. A large offset moves the wave off the screen.
5. Channel 3: is something on AUDIO IN, and is VOLUME up? A steady voltage never shows on it.
6. The wire may be in GND of SIGNAL INPUTS. The order is IN1, GND, IN2, GND.

No Scope found by this server: is the USB cable one that also carries data? Another program can have the port open.
Close it, or wait.

Both power lights dark: pull the plug and look for a short, see the topic power. Take all wires out of the POWER
header. Do the lights come back? Put the wires back one by one, switching off each time.

The wave has flat tops:
- Flat or cut off only on the screen of the Scope: the wave is higher than 2 grid lines. Choose more volts per line.
- Flat in the numbers as well, and "clipped" is reported: the range is far too small. Choose more volts per line.
- Flat at about 10 or 11 V: the op-amp has reached its supply. Lower the gain or the input.
- Flat at about 0.6 V: a diode or the base of a transistor is in the way.

A chip gets hot. Switch off at once, and do not touch the top of the chip. Look for + and - swapped, the notch on the
wrong side, TL072 wired as TL074, or an output connected to GND or another output. A chip that was hot may be broken.
Try another.

Hum or noise:
- A ground wire is missing. Each rail for GND needs its own wire, and everything must share GND.
- An input is open. Connect unused AUDIO IN holes and unused chip inputs as told in audio and parts.
- No 100 nF at the chip. Very fast noise that comes and goes with a finger near it often is that.
- 50 or 60 Hz in the spectrum is mains hum (general). Shorter wires and distance from adapters help.

The output sticks at one side, near +12 or -12 V: feedback goes to the + input, or it is missing. Or the input has a DC
voltage.

The wave runs across the screen: the trigger level is outside the wave, or source is another channel.

Works now and then: a loose wire or a leg that does not go deep enough. Press every part and wire in, Labor off.

A pot does nothing or works backwards, or a jack is silent: wrong row. Upper slot is odd numbers, lower slot is even.

## safety: What can go wrong, and how to avoid it
The voltages of the Labor are low and not dangerous for people. Parts can get very hot, and the adapter is on mains
power: do not open it.

For the user:
- Headphones: VOLUME down before switching on or changing anything. Take them off while you try something new.
- Hot parts burn. Smoke or smell: pull the plug.
- An electrolytic capacitor that is reversed, or gets too high a voltage, can burst. Check the stripe, and keep your
  face away the first time.

For the parts:
- Switch off before every change. Also for a single wire.
- Never connect two of +12V, -12V, +5V and GND to each other. The same goes for two outputs.
- A chip has a notch or a dot at pin 1. Turned round it has its supply backwards, and that is a short.
- CMOS chips (40106, 4017, 4015) go between +5V or +12V and GND. Never between +12V and -12V, that is 24 V.
- An LED always has a resistor in series.
- Test a switch with a multimeter before you wire it, see the topic lower-board.
- The outer holes 1, 2, 15 and 16 of the lower headers are GND.
- The protection against shorts helps, but the manual says it is not fully safe. Do not test it on purpose.

For the Scope:
- Only signals of the Labor, and only between -10 and +10 V. Not the 12 V supplies, no other synthesizer, no amplifier
  output, and never anything that is connected to the mains.
- Put the Scope and other add-ons in or out with the Labor off.

For outside gear: the Labor gives signals up to about 8 V, and your own circuit up to nearly 12 V. That is normal for
modular synthesizers, but far too much for a microphone or phone input. Use AUDIO with VOLUME low for an audio
interface.

If you are not sure that a connection is safe, do not guess. Ask for the Labor to be switched off, and go through it
together.
