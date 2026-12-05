/* Runs the reference encoder and decoder together in one process, one frame
   each in turn, as a full duplex call would.
   usage: duplex in.pcm in.ser out.ser out.pcm swap|naive                   */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "source.h"

extern Word16 *new_speech;
extern Word16 last_ener_cod, last_ener_pit;

int main(int argc, char **argv)
{
    Word16 syn[240], ana[23], serial[138], rx[138], parm[24], out[240];
    Word16 enc_cod, enc_pit, dec_cod, dec_pit;
    int swap, more_tx = 1, more_rx = 1;
    FILE *fp, *fr, *fs, *fo;

    if (argc != 6) return 2;
    swap = strcmp(argv[5], "swap") == 0;
    fp = fopen(argv[1], "rb"); fr = fopen(argv[2], "rb");
    fs = fopen(argv[3], "wb"); fo = fopen(argv[4], "wb");
    if (!fp || !fr || !fs || !fo) return 2;

    Init_Pre_Process();
    Init_Coder_Tetra();
    enc_cod = last_ener_cod; enc_pit = last_ener_pit;
    Init_Decod_Tetra();
    dec_cod = last_ener_cod; dec_pit = last_ener_pit;

    while (more_tx || more_rx) {
        if (more_tx && (more_tx = fread(new_speech, 2, 240, fp) == 240)) {
            if (swap) { last_ener_cod = enc_cod; last_ener_pit = enc_pit; }
            Pre_Process(new_speech, 240);
            Coder_Tetra(ana, syn);
            Prm2bits_Tetra(ana, serial);
            if (swap) { enc_cod = last_ener_cod; enc_pit = last_ener_pit; }
            fwrite(serial, 2, 138, fs);
        }
        if (more_rx && (more_rx = fread(rx, 2, 138, fr) == 138)) {
            if (swap) { last_ener_cod = dec_cod; last_ener_pit = dec_pit; }
            Bits2prm_Tetra(rx, parm);
            Decod_Tetra(parm, out);
            Post_Process(out, 240);
            if (swap) { dec_cod = last_ener_cod; dec_pit = last_ener_pit; }
            fwrite(out, 2, 240, fo);
        }
    }
    fclose(fs); fclose(fo);
    return 0;
}
