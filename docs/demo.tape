Output docs/demo.gif

Set Shell "bash"
Set FontSize 15
Set Width 1100
Set Height 680
Set Padding 22
Set Theme "Catppuccin Mocha"
Set TypingSpeed 35ms

Hide
Type "cd /tmp/dc-demo && clear"
Enter
Sleep 400ms
Show

Type "# 1. Catch visual & semantic defects in an LLM-generated Mermaid draft"
Enter
Sleep 400ms
Type "diagram-craft verify draft.mmd --strict"
Enter
Sleep 2400ms

Type "# 2. Auto-heal syntax, wrap long labels, and re-verify cleanly"
Enter
Sleep 400ms
Type "diagram-craft heal draft.mmd -o clean.mmd && diagram-craft verify clean.mmd"
Enter
Sleep 2000ms

Type "# 3. Instant Unicode ASCII preview + Retina 2x PNG (zero Chromium!)"
Enter
Sleep 400ms
Type "diagram-craft render v2.mmd --format ascii"
Enter
Sleep 2600ms

Type "diagram-craft render v2.mmd -o arch.png --theme editorial --scale 2 --strict && ls -lh arch.png"
Enter
Sleep 1800ms

Type "# 4. Semantic IR diff between architecture v1 and v2"
Enter
Sleep 400ms
Type "diagram-craft diff v1.mmd v2.mmd"
Enter
Sleep 3200ms
