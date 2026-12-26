---
title: Keys and the player window
description: Keyboard shortcuts, the mouse, screenshots and closing a machine.
---

Each machine runs in its own player window. It opens where you left it,
at the same size. On macOS, Ctrl+Alt in the tables below is ⌥⌘
(Option+Command).

## The machine

| Keys | What |
|---|---|
| Ctrl+Alt+G | Release the mouse. Click in the window to take it again |
| Ctrl+Alt+M | Seamless mouse on and off while the machine runs |
| Ctrl+Alt+K | Send shortcuts like the Windows key and Alt+Tab to the machine, or back to your computer |
| Ctrl+Alt+Shift+D | Ctrl+Alt+Del in the machine |
| Ctrl+Alt+Shift+P | Pause and resume |
| Alt+F4, Ctrl+Q (⌘Q) | Close the player. It asks first |

The *Machine* menu also has **Reset** and **Power Button**. The power
button asks Windows to shut down, as on a real PC. It's the clean way to
turn a machine off.

*Machine* > **Disc** swaps the disc in the machine's CD drive, and
*Machine* > **Floppy** the floppy in its floppy drive. See
[Discs and the disc shelf](../discs/).

## The view

| Keys | What |
|---|---|
| Ctrl+Alt+Shift+F | Full screen on and off. On macOS, use the green button or *View* > *Enter Full Screen* |
| Ctrl+Alt+0 | Scale: the largest that fits |
| Ctrl+Alt+1 to 4 | Scale: 1x to 4x |
| Ctrl+Alt+Shift+0 | Fit the window to the picture |
| Ctrl+Alt+P | Show or hide the performance overlay |
| Ctrl+Alt+S | Save a screenshot of the machine's raw display output |
| Ctrl+Alt+Shift+S | Save a screenshot of the picture as the window shows it, CRT shader included, without the black bars around it |

Screenshots go to your Pictures folder, in `2ksbox`, numbered
`2ksbox-0001.png`, `2ksbox-0002.png` and so on. The Mac App Store
version and the Flatpak save them to your machines folder instead
(Help > Open Machines Folder).

## The performance overlay

*View* > **Performance** (Ctrl+Alt+P) shows how a game runs, in the
picture's top left corner:

- **FPS** is the frames the game showed in the last second, and **1% low**
  the rate of its slowest ones. A game in a window or without 3D shows
  **updates/s** instead, how often the screen changed. On Windows 7 and
  11 the figures are the whole desktop's.
- The graph has a bar for each of the last 180 frames, the newest on the
  right. Taller is slower. Green bars keep up with the machine's screen,
  yellow and red ones don't. The line is the time a frame has.
- **CPU** is how busy the machine's processor keeps your computer. Near
  100%, the processor is what limits the game. It isn't shown on a Mac,
  or for a Windows 11 machine on a Windows computer.
- **player** is the time 2ksbox takes to show a finished frame, and
  **skipped** the frames replaced by a newer one before they were shown.

Screenshots leave the overlay out.

## The mouse

Windows machines start with **Seamless mouse** on. Your pointer is the
machine's pointer, and it moves in and out of the window freely.

Some games want a real PS/2 mouse that the window holds on to. Turn
**Seamless mouse** off with *Machine* > **Seamless Mouse** (Ctrl+Alt+M)
while the machine runs. Then a click takes the pointer into the window,
and Ctrl+Alt+G gives it back. The title bar reminds you while the
window holds the pointer. Ctrl+Alt+M again turns seamless mouse back on.

The switch lasts until the player closes. To start a machine with
seamless mouse off every time, turn it off on the machine's **Input**
page.

## The window title

The title tells you when something is captured:

- *(Ctrl+Alt+G releases the mouse)*: the window holds the pointer.
- *(Ctrl+Alt+K sends shortcuts to the guest)*: the Windows key and
  Alt+Tab go to your computer, not the machine.

## Closing

Closing the player window turns the machine off at once, like pulling
the plug, so the player asks first. Unsaved work in the machine is lost.

Shut the machine down from its own Start menu, or with *Machine* >
**Power Button**, when you can. A Windows 98 machine pulled off this way
runs ScanDisk on its next start.
