/*
 * Template instantiation for the Meshtastic SX1262 radio adapter.
 *
 * Meshtastic puts the SX126x template implementation in SX126xInterface.cpp
 * and instantiates it from a dedicated translation unit (upstream
 * InterfacesTemplates.cpp also pulls in unrelated radio drivers).  We build
 * only the SX1262 instantiation, including the unmodified upstream sources.
 */
#include <mesh/SX126xInterface.cpp>
#include <mesh/SX1262Interface.cpp>

template class SX126xInterface<SX1262>;
