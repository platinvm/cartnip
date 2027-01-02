// The virtual writers of the classes whose reading code is cut out by cut.py; never called.
#include "charwidths.h"
#include "cmap.h"
namespace NintyFont::NTR::Format
{
    void CharWidths::serialize(BinaryTools::BinaryWriter *) {}
    void CMAP::serialize(BinaryTools::BinaryWriter *, BinaryTools::BlockLinker *) {}
}
