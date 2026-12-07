/* The only entry points of the codec library. Calls must not overlap. */
#include <string.h>
#include "source.h"

#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif

extern Word16 *new_speech;
extern Word16 last_ener_cod, last_ener_pit;

/* The coder and the decoder each need their own copy of these two. */
static Word16 coder_cod, coder_pit, decoder_cod, decoder_pit;

EXPORT void shackline_decoder_reset(void)
{
    Init_Decod_Tetra();
    decoder_cod = last_ener_cod;
    decoder_pit = last_ener_pit;
}

/* bits: 137 values of 0 or 1. out: 240 samples. */
EXPORT void shackline_decode(const unsigned char *bits, int bad, short *out)
{
    Word16 serial[138], parm[24];
    int i;

    serial[0] = bad ? 1 : 0;
    for (i = 0; i < 137; i++)
        serial[i + 1] = bits[i] & 1;
    last_ener_cod = decoder_cod;
    last_ener_pit = decoder_pit;
    Bits2prm_Tetra(serial, parm);
    Decod_Tetra(parm, out);
    Post_Process(out, 240);
    decoder_cod = last_ener_cod;
    decoder_pit = last_ener_pit;
}

EXPORT void shackline_coder_reset(void)
{
    Init_Pre_Process();
    Init_Coder_Tetra();
    coder_cod = last_ener_cod;
    coder_pit = last_ener_pit;
}

/* samples: 240. bits: receives 137 values of 0 or 1. */
EXPORT void shackline_encode(const short *samples, unsigned char *bits)
{
    Word16 serial[138], parm[23], synthesis[240];
    int i;

    if (!new_speech)
        return;
    last_ener_cod = coder_cod;
    last_ener_pit = coder_pit;
    memcpy(new_speech, samples, 240 * sizeof(Word16));
    Pre_Process(new_speech, 240);
    Coder_Tetra(parm, synthesis);
    Prm2bits_Tetra(parm, serial);
    coder_cod = last_ener_cod;
    coder_pit = last_ener_pit;
    for (i = 0; i < 137; i++)
        bits[i] = (unsigned char)(serial[i + 1] & 1);
}
