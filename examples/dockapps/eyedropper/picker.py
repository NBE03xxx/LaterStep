"""Render only the color explicitly chosen by the user."""
import sys
import cairo
import gi
gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg


def render(code):
    image = cairo.ImageSurface(cairo.FORMAT_RGB24, 60, 60)
    cr = cairo.Context(image)
    cr.set_source_rgb(*(v / 255 for v in bytes.fromhex(code[1:])))
    cr.paint()
    cr.set_source_rgba(0, 0, 0, .25)
    cr.rectangle(.5, .5, 59, 59)
    cr.set_line_width(1)
    cr.stroke()
    cr.save()
    cr.translate(9, 0)
    cr.scale(.72, .72)
    viewport = Rsvg.Rectangle()
    viewport.width = viewport.height = 60
    pipette.render_document(cr, viewport)
    cr.restore()
    cr.set_source_rgb(.07, .09, .11)
    cr.rectangle(2, 43, 56, 15)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.select_font_face("monospace", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    cr.set_font_size(12)
    cr.move_to(5, 55)
    cr.show_text(code)
    image.flush()
    sys.stdout.buffer.write(image.get_data())
    sys.stdout.buffer.flush()


pipette = Rsvg.Handle.new_from_file("pipette.svg")
render("#829CA6")
for line in sys.stdin:
    if line.startswith("COLOR "):
        render(line.split()[1])
