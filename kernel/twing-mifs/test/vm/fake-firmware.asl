/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Fake MIFS firmware and battery for VM tests. Written from the protocol notes
 * in specs/002-mifs-driver, so it cannot confirm the real firmware.
 */
DefinitionBlock ("", "SSDT", 2, "TWING", "FAKEMIFS", 1)
{
    Scope (\_SB)
    {
        /* State */
        Name (FLIM, 6)      /* limit code */
        Name (FMOD, 9)      /* performance mode */
        /* Observations */
        Name (FLOG, 0)      /* limit writes, one hex digit each: code + 1 */
        Name (FBAD, 0)      /* malformed or unknown requests */
        Name (FGAP, 0)      /* 100 ns units between a reset and the next write */
        Name (FTIM, 0)
        /* Faults: how many of the next calls are affected */
        Name (FREJ, 0)      /* writes below 100% rejected */
        Name (FIGN, 0)      /* writes below 100% accepted but ignored */
        Name (FRST, 0)      /* resets to 100% rejected */
        Name (FRDF, 0)      /* limit reads rejected */
        Name (FACP, 1)      /* AC connected */

        Method (FSET, 2, Serialized)
        {
            Switch (ToInteger (Arg0))
            {
                Case (0) { FLIM = Arg1 }
                Case (1) { FMOD = Arg1 }
                Case (2) { FLOG = Arg1 }
                Case (3) { FBAD = Arg1 }
                Case (4) { FGAP = Arg1 }
                Case (5) { FREJ = Arg1 }
                Case (6) { FIGN = Arg1 }
                Case (7) { FRST = Arg1 }
                Case (8) { FRDF = Arg1 }
                Case (9)
                {
                    FACP = Arg1
                    Notify (ADP1, 0x80)
                }
            }
            Return (0)
        }

        Device (WMI0)
        {
            Name (_HID, EisaId ("PNP0C14"))
            Name (_UID, "MIFS")
            Name (_WDG, Buffer ()
            {
                0x48, 0xFB, 0x0B, 0xB6, 0x5B, 0x3E, 0xE4, 0x49,
                0xA0, 0xE9, 0x8C, 0xFF, 0xE1, 0xB3, 0x43, 0x4B,
                0x41, 0x41, 0x01, 0x02
            })

            Method (WMAA, 3, Serialized)
            {
                Name (OUTB, Buffer (32) {})
                Name (SUMB, 0)
                Local7 = Buffer (32) {}
                OUTB = Local7

                If (SizeOf (Arg2) != 32)
                {
                    FBAD++
                    Return (OUTB)
                }

                /* Bytes 1, 3, 4 and 6 are checked below; the rest must be 0. */
                SUMB = 0
                Local0 = 0
                While (Local0 < 32)
                {
                    If (Local0 != 1 && Local0 != 3 && Local0 != 4 && Local0 != 6)
                    {
                        SUMB += DerefOf (Arg2 [Local0])
                    }
                    Local0++
                }
                Local1 = DerefOf (Arg2 [1])
                Local3 = DerefOf (Arg2 [3])
                Local4 = DerefOf (Arg2 [4])
                Local6 = DerefOf (Arg2 [6])
                OUTB [1] = 0x80
                OUTB [3] = Local3
                OUTB [4] = Local4
                Sleep (2)

                If (Arg1 != 1 || SUMB != 0)
                {
                    FBAD++
                    OUTB [1] = 0xE0
                    Return (OUTB)
                }

                If (Local1 == 0xFA && Local6 == 0)
                {
                    If (Local3 == 0x08 && Local4 == 0)
                    {
                        OUTB [4] = FMOD
                        Return (OUTB)
                    }
                    If (Local3 == 0x10 && Local4 == 0x02)
                    {
                        If (FRDF > 0)
                        {
                            FRDF--
                            OUTB [1] = 0xE0
                            Return (OUTB)
                        }
                        OUTB [6] = FLIM
                        Return (OUTB)
                    }
                    If (Local3 == 0x10 && Local4 == 0x06)
                    {
                        OUTB [6] = 100
                        Return (OUTB)
                    }
                }

                If (Local1 == 0xFB && Local3 == 0x10 && Local4 == 0x02)
                {
                    /* The echo in byte 3 is known for reads only. */
                    OUTB [3] = 0
                    FLOG = (FLOG << 4) | ((Local6 + 1) & 0x0F)
                    OUTB [6] = Local6
                    If (Local6 == 0)
                    {
                        If (FRST > 0)
                        {
                            FRST--
                            OUTB [1] = 0x00
                            Return (OUTB)
                        }
                        FLIM = 0
                        FTIM = Timer
                        Return (OUTB)
                    }
                    If (Local6 == 1 || Local6 >= 5 && Local6 <= 8)
                    {
                        FGAP = Timer - FTIM
                        If (FREJ > 0)
                        {
                            FREJ--
                            OUTB [1] = 0x00
                            Return (OUTB)
                        }
                        If (FIGN > 0)
                        {
                            FIGN--
                            Return (OUTB)
                        }
                        FLIM = Local6
                        Return (OUTB)
                    }
                }

                FBAD++
                OUTB [1] = 0xE0
                Return (OUTB)
            }
        }

        Device (ADP1)
        {
            Name (_HID, "ACPI0003")
            Name (_PCL, Package () { \_SB })
            Method (_PSR) { Return (FACP) }
            Method (_STA) { Return (0x0F) }
        }

        Device (BAT0)
        {
            Name (_HID, EisaId ("PNP0C0A"))
            Name (_UID, 0)
            Name (_PCL, Package () { \_SB })
            Method (_STA) { Return (0x1F) }
            Name (_BIF, Package ()
            {
                0, 68200, 71900, 1, 15480, 3000, 1000, 100, 100,
                "FAKE", "0", "LION", "TWING"
            })
            Name (_BST, Package () { 1, 7000, 43000, 16000 })
        }
    }
}
