---
layout: home

hero:
  name: Hazel
  text: A Wayland compositor configured in Lua
  tagline: Built on smithay. Windows, layouts, title bars and animations are Lua you can reload while it runs.
  actions:
    - theme: brand
      text: Install Hazel
      link: /guide/installation
    - theme: alt
      text: Lua reference
      link: /reference/

features:
  - title: Layouts in Lua
    details: Each output has its own layout, dwindle, master or floating, written in Lua and switched while windows spring to their new places.
  - title: Animated properties
    details: Window positions, sizes, opacity and drawables take springs and tweens that carry on smoothly when interrupted.
  - title: Drawing
    details: Rectangles, text, PNG and SVG images and live pictures of windows, on an output, on a window or across the desktop.
  - title: A socket into Lua
    details: hazel eval and hazel repl run Lua inside the running compositor.
---
