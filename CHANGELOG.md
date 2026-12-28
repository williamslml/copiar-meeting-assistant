# Changelog

## [0.1.5](https://github.com/williamslml/copiar-meeting-assistant/compare/v0.1.4...v0.1.5) (2026-12-28)


### Changed

* **deps:** quitar las features de tokio repetidas en las pruebas ([7a1c7f6](https://github.com/williamslml/copiar-meeting-assistant/commit/7a1c7f631d0f390e18687b3a56a10999fec5413d))

## [0.1.4](https://github.com/williamslml/copiar-meeting-assistant/compare/v0.1.3...v0.1.4) (2026-12-28)


### Added

* **attachments:** convertir a Markdown PDF, Word, Excel y PowerPoint ([c4dc578](https://github.com/williamslml/copiar-meeting-assistant/commit/c4dc578bd78e76933f52c46726206650b078a285)), refs [#25](https://github.com/williamslml/copiar-meeting-assistant/issues/25)

## [0.1.3](https://github.com/williamslml/copiar-meeting-assistant/compare/v0.1.2...v0.1.3) (2026-12-27)


### Added

* **audio:** escuchar también el micrófono si se activa ([b08bdae](https://github.com/williamslml/copiar-meeting-assistant/commit/b08bdaeb5772f7e5527a036cf777a2b3ab596f7b))
* **history:** buscar también en lo que se habló ([3fd5b7c](https://github.com/williamslml/copiar-meeting-assistant/commit/3fd5b7c762ffcf9bac4883161e75b0fad094d45e))
* **history:** guardar una sesión en un archivo ([fe7f799](https://github.com/williamslml/copiar-meeting-assistant/commit/fe7f799be92813a201202a0c8c6de41440df0ab5))
* **history:** resumir la sesión al terminarla ([3539bd0](https://github.com/williamslml/copiar-meeting-assistant/commit/3539bd0a5fe940f336cee549a84046093526ac78))
* **practice:** practicar una conversación con una persona simulada ([ae7d6eb](https://github.com/williamslml/copiar-meeting-assistant/commit/ae7d6ebaea82eb8d401e390eef00babcf6e55362))
* **updates:** avisar cuando hay una versión más reciente ([0efd2e8](https://github.com/williamslml/copiar-meeting-assistant/commit/0efd2e8f2e379423f88173c12b842319a5fcbff9))


### Fixed

* **attachments:** no congelar la ventana mientras se eligen adjuntos ([aa8c588](https://github.com/williamslml/copiar-meeting-assistant/commit/aa8c588ddd3e9910b20772498a37de8486f5558a)), refs [#36](https://github.com/williamslml/copiar-meeting-assistant/issues/36)
* **connection:** aclarar las claves de API y meter el ojo en el campo ([35f0cde](https://github.com/williamslml/copiar-meeting-assistant/commit/35f0cdee5c602cc7180167a5cf8a638ed2f09c22))
* **connection:** pegar la clave con el botón derecho ([2eb4564](https://github.com/williamslml/copiar-meeting-assistant/commit/2eb45648f75b560747ac3945bc5559a5bf426abc)), refs [#39](https://github.com/williamslml/copiar-meeting-assistant/issues/39)
* **gemini:** nombrar a cada persona según el perfil al reconectar ([aeaefbe](https://github.com/williamslml/copiar-meeting-assistant/commit/aeaefbec144b310f232dd8a2164d3c64b6f19e68)), refs [#17](https://github.com/williamslml/copiar-meeting-assistant/issues/17)
* **history:** no poner una respuesta antes de lo que se oyó primero ([96c5950](https://github.com/williamslml/copiar-meeting-assistant/commit/96c59501b66760eff22a87b7225e78356bb11675)), refs [#44](https://github.com/williamslml/copiar-meeting-assistant/issues/44)
* **practice:** resumir el aviso previo a una línea por punto ([e5b8c59](https://github.com/williamslml/copiar-meeting-assistant/commit/e5b8c592a58c0b6ece7b72aad13eb3c22e8966fc)), refs [#46](https://github.com/williamslml/copiar-meeting-assistant/issues/46)

## [0.1.2](https://github.com/williamslml/copiar-meeting-assistant/compare/v0.1.1...v0.1.2) (2026-12-26)


### Fixed

* **app:** abrir aunque falle la bandeja o un atajo y decir cuál no funciona ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **attachments:** no perder el error de un adjunto al leer otro a la vez ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **history:** guardar en lo hablado las preguntas contestadas por la vía de respaldo ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **history:** no dejar temporales ni archivos dañados al borrar ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **session:** contestar una sola vez la frase cortada por el cambio de clave ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **session:** esperar en Capturar la respuesta de su propia petición ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **session:** guardar la sesión y abrir el audio sin detener la ventana ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **session:** reenviar la pantalla a cada conexión nueva ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **settings:** no cifrar ni guardar la clave en cada tecla ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **settings:** quitar el aviso de ajustes restablecidos al salir de la pantalla ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))
* **ui:** conservar el tema elegido cuando Windows usa el contrario ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))


### Changed

* dividir la app en módulos y corregir los fallos encontrados ([612f803](https://github.com/williamslml/copiar-meeting-assistant/commit/612f8030eb2f85e72bb3a0417d6e6f6d466bfdf7))

## [0.1.1](https://github.com/williamslml/copiar-meeting-assistant/compare/v0.1.0...v0.1.1) (2026-12-25)


### Added

* cambiar el logo y añadir la licencia y la guía de uso ([88001a7](https://github.com/williamslml/copiar-meeting-assistant/commit/88001a717190376d16378d21bdbd7fa5541ca316))
* **connection:** usar hasta cinco claves y seguir al agotar la cuota ([d23d0dc](https://github.com/williamslml/copiar-meeting-assistant/commit/d23d0dcbd50ec807a695bde28180d57af2efa63b))


### Fixed

* **app:** aguantar cortes, archivos dañados y errores sin perder datos ([d467c2c](https://github.com/williamslml/copiar-meeting-assistant/commit/d467c2cc010238f13d837e86d530b23b43bb6404))


### Changed

* corregir los avisos del linter y formatear el código ([229835d](https://github.com/williamslml/copiar-meeting-assistant/commit/229835db416ce3a4389aebaf298cc353d0ed2671))

## 0.1.0 (2026-12-16)


### Added

* publicar copIAr con el estándar de organización ([ab631fc](https://github.com/williamslml/copiar-meeting-assistant/commit/ab631fca271af663b795eb659387e82b5abe4455))
