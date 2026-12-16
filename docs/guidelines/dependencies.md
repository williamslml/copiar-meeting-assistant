# Dependencias

Cuándo se añade una dependencia, cómo se elige y cómo se mantiene al día.

## Añadir

- Solo si resuelve algo que el lenguaje o una dependencia que ya está no resuelve en pocas líneas.
- Se justifica en la solicitud de cambios: qué resuelve y qué alternativas se miraron.

## Elegir

- Licencia compatible con la del proyecto.
- Mantenida: publicaciones recientes y sin issues de seguridad abiertos.
- Pequeña: sin arrastrar más dependencias de las necesarias.

## Versiones

- Cargo, con los rangos en `Cargo.toml` y las versiones exactas en `Cargo.lock`, que se sube al repositorio.

## Actualizar

- En GitHub, Dependabot propone las actualizaciones cada semana; sin GitHub, se revisan una vez al mes. Las de seguridad se aplican primero.
- Una actualización con cambios incompatibles va en su propia solicitud de cambios, con su prueba.
