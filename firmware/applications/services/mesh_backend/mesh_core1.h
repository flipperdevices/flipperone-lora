#pragma once

typedef void (*MeshBackendCore1Entry)(void);

void mesh_core1_launch(MeshBackendCore1Entry entry);
void mesh_core1_reset(void);
