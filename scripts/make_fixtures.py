"""Builds the sample files in core/tests/fixtures. Each one is stuffed with
the kind of metadata a real phone, camera or office suite leaves behind.

Needs Pillow, pikepdf, python-docx, odfpy and ffmpeg on PATH.
"""
import subprocess
import zipfile
from pathlib import Path

from PIL import Image, PngImagePlugin

OUT = Path(__file__).resolve().parent.parent / "core" / "tests" / "fixtures"
OUT.mkdir(parents=True, exist_ok=True)

XMP = (
    '<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">'
    '<rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" '
    'xmp:CreatorTool="Adobe Lightroom 9.2"><dc:creator><rdf:Seq><rdf:li>Mario Rossi</rdf:li></rdf:Seq>'
    "</dc:creator></rdf:Description></rdf:RDF></x:xmpmeta>"
)


def photo():
    img = Image.new("RGB", (64, 48))
    for x in range(64):
        for y in range(48):
            img.putpixel((x, y), (x * 4, y * 5, 128))
    return img


def exif():
    e = Image.Exif()
    e[0x010F] = "Google"
    e[0x0110] = "Pixel 10 Pro"
    e[0x0131] = "HDR+ 1.0.712"
    e[0x0132] = "2025:08:14 19:42:07"
    e[0x0112] = 6  # rotated 90° CW
    e[0x013B] = "Mario Rossi"
    ifd = e.get_ifd(0x8769)
    ifd[0x9003] = "2025:08:14 19:42:07"
    ifd[0xA431] = "48151623"
    ifd[0x829A] = (1, 120)
    gps = e.get_ifd(0x8825)
    gps[1], gps[2] = "N", (38.0, 4.0, 59.5)
    gps[3], gps[4] = "E", (13.0, 35.0, 57.8)
    return e


def empty_gps():
    """What a Pixel writes with "Save location" off: the GPS block is there,
    but every value is 0/0 or NUL bytes."""
    from PIL.TiffImagePlugin import IFDRational

    e = Image.Exif()
    e[0x010F], e[0x0110] = "Google", "Pixel 10 Pro"
    gps = e.get_ifd(0x8825)
    nothing = IFDRational(0, 0)
    gps[1], gps[2] = "\0", (nothing, nothing, nothing)
    gps[3], gps[4] = "\0", (nothing, nothing, nothing)
    gps[5], gps[6] = b"\0", nothing
    gps[29] = "\0" * 10
    return e


def images():
    photo().save(OUT / "no_location.jpg", exif=empty_gps(), quality=85)
    photo().save(OUT / "photo.jpg", exif=exif(), quality=85, xmp=XMP.encode(), comment=b"shot at nonna's")
    info = PngImagePlugin.PngInfo()
    info.add_text("Author", "Mario Rossi")
    info.add_text("parameters", "a cat in a spacesuit, steps 30, seed 1234")
    info.add_itxt("XML:com.adobe.xmp", XMP)
    photo().save(OUT / "screenshot.png", pnginfo=info, exif=exif())
    photo().save(OUT / "photo.webp", exif=exif(), xmp=XMP.encode(), quality=80)


def pdf():
    import pikepdf
    from pikepdf import Dictionary, Name

    pdf = pikepdf.new()
    page = pdf.add_blank_page(page_size=(300, 200))
    # the JPEG goes in untouched, EXIF included, like most PDF exporters do
    img = pikepdf.Stream(pdf, (OUT / "photo.jpg").read_bytes())
    img.Type, img.Subtype, img.Filter = Name.XObject, Name.Image, Name.DCTDecode
    img.Width, img.Height, img.BitsPerComponent, img.ColorSpace = 64, 48, 8, Name.DeviceRGB
    page.Resources = Dictionary(XObject=Dictionary(Im0=img))
    page.Contents = pdf.make_stream(b"q 128 0 0 96 20 20 cm /Im0 Do Q")
    with pdf.open_metadata() as meta:
        meta["dc:creator"] = ["Mario Rossi"]
    pdf.docinfo["/Author"] = "Mario Rossi"
    pdf.docinfo["/Title"] = "Bilancio 2025 - riservato"
    pdf.docinfo["/Creator"] = "Microsoft Word for Microsoft 365"
    pdf.docinfo["/CreationDate"] = "D:20250814194207+02'00'"
    pdf.save(OUT / "report.pdf")


def docx():
    import docx

    d = docx.Document()
    d.add_paragraph("Ciao")
    d.add_picture(str(OUT / "photo.jpg"))
    p = d.core_properties
    p.author, p.last_modified_by, p.title = "Mario Rossi", "Luca Bianchi", "Offerta cliente"
    d.save(OUT / "offer.docx")


def odt():
    from odf.opendocument import OpenDocumentText
    from odf.meta import InitialCreator
    from odf.dc import Creator, Title
    from odf.text import P

    d = OpenDocumentText()
    d.meta.addElement(InitialCreator(text="Mario Rossi"))
    d.meta.addElement(Creator(text="Luca Bianchi"))
    d.meta.addElement(Title(text="Lettera"))
    d.text.addElement(P(text="Ciao"))
    d.save(str(OUT / "letter.odt"))


def media():
    ff = ["ffmpeg", "-y", "-loglevel", "error"]
    subprocess.run(
        ff + ["-f", "lavfi", "-i", "testsrc=size=64x48:rate=10:duration=1",
              "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "libx264", "-pix_fmt", "yuv420p",
              "-c:a", "aac", "-shortest",
              "-metadata", "location=+38.0832+013.5994/", "-metadata", "make=Google",
              "-metadata", "model=Pixel 10 Pro", "-metadata", "creation_time=2025-08-14T19:42:07Z",
              "-metadata", "title=Compleanno", "-movflags", "+faststart+use_metadata_tags",
              str(OUT / "clip.mp4")],
        check=True,
    )
    subprocess.run(
        ff + ["-f", "lavfi", "-i", "sine=duration=1", "-c:a", "libmp3lame", "-b:a", "64k",
              "-metadata", "title=Demo", "-metadata", "artist=Mario Rossi",
              "-metadata", "comment=registrato in camera mia", "-id3v2_version", "3", "-write_id3v1", "1",
              str(OUT / "voice.mp3")],
        check=True,
    )


if __name__ == "__main__":
    images()
    pdf()
    docx()
    odt()
    media()
    for f in sorted(OUT.iterdir()):
        print(f"{f.name:16} {f.stat().st_size:>7} B")
