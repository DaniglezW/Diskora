# Diskora

Diskora es un analizador de espacio en disco para Windows. Muestra qué carpetas y archivos ocupan el disco, con una lista ordenada y un mapa de bloques. La ventana se mantiene ligera: el análisis corre en segundo plano y el dibujo es nativo, sin cargar la GPU.

![Análisis de una unidad con lista y mapa de bloques](docs/media/analisis.png)

## Qué resuelve

Cuando el disco se llena, hace falta ver el origen del espacio ocupado sin esperar a que el Explorador calcule cada carpeta. Diskora recorre la unidad, ordena por tamaño y deja entrar en cada carpeta con un clic.

- Lista de carpetas y de los archivos más grandes.
- Mapa de bloques: el área de cada rectángulo corresponde al tamaño.
- Tamaños en espacio real de disco, redondeados al clúster.
- Acciones habituales: abrir la ubicación, copiar la ruta, analizar esa carpeta o enviar a la papelera.

## Capturas

### Inicio

Elige una unidad, abre el último análisis o arrastra una carpeta a la ventana.

![Pantalla de inicio con las unidades del equipo](docs/media/inicio.png)

### Archivos más grandes

La vista **Más grandes** reúne los archivos que más ocupan dentro de la carpeta abierta.

![Lista de los archivos más grandes](docs/media/archivos.png)

### Apariencia

Temas, acento, densidad, tamaño de letra e iconos. El color de foco y el de selección se pueden cambiar por separado.

![Ajustes de apariencia](docs/media/ajustes-apariencia.png)

### Colores

Fondo, barras, paneles, texto, acento, foco, selección y hover se eligen desde una paleta.

![Ajustes de colores](docs/media/ajustes-colores.png)

### Barra y lista

Los botones pueden mostrar iconos, texto o ambos. También se puede ocultar el mapa, los tipos de archivo, el porcentaje o el número de elementos.

![Ajustes de la barra de herramientas](docs/media/ajustes-barra.png)

### Atajos

`F1` abre la lista de atajos dentro de la aplicación.

![Panel de atajos de teclado](docs/media/atajos.png)

## Uso

1. Abre `Diskora.exe`.
2. Pulsa una unidad, o arranca directamente sobre una carpeta:

```powershell
.\Diskora.exe D:\Juegos
```

3. Entra en una carpeta con doble clic. El mapa también se puede pulsar.
4. Clic derecho sobre un elemento: abrir ubicación, copiar ruta, analizar esa carpeta o enviar a la papelera.
5. Arrastra una carpeta a la ventana para analizarla.

La ruta de arriba se puede editar. `Intro` abre esa ubicación en el Explorador. `Ctrl+Intro` la analiza en Diskora.

## Atajos

| Atajo | Acción |
| --- | --- |
| `F1` | Mostrar u ocultar la ayuda |
| `F5` o `Ctrl+R` | Reescanear |
| `Ctrl+L` o `Alt+D` | Editar la ruta |
| `Intro` en la ruta | Abrir en el Explorador |
| `Ctrl+Intro` en la ruta | Analizar esa carpeta |
| `Ctrl+F` | Filtrar la lista |
| `Ctrl+C` | Copiar la ruta |
| `Ctrl+E` | Abrir la carpeta actual en el Explorador |
| `Ctrl+Mayús+E` | Mostrar el elemento seleccionado |
| `Alt+Izquierda` / `Alt+Derecha` | Historial |
| `Alt+Arriba` o `Retroceso` | Subir a la carpeta superior |
| `Ctrl+1` / `Ctrl+2` | Carpetas o archivos más grandes |
| `Ctrl+M` | Mostrar u ocultar el mapa |
| `Ctrl+,` | Abrir Ajustes |
| `Supr` | Enviar a la papelera |
| `1`–`9` en el inicio | Analizar esa unidad |
| `Esc` | Detener el análisis o subir de carpeta |

## Personalización

**Ajustes** está dividido en Apariencia, Colores, Barra, Análisis y Ventana.

- Temas: Sistema, Oscuro, Claro, OLED, Noche, Bosque y Arena.
- Acento de Windows, o un color propio.
- Color de foco y color de selección.
- Densidad compacta o normal, tamaño de letra, ventana compacta e iconos.
- Unidades en base 1024 o 1000.
- Número de hilos del análisis.
- Opción de omitir archivos ocultos o de sistema.
- Confirmación antes de enviar a la papelera.

Las preferencias se guardan en `%APPDATA%\Diskora\ajustes.ini`.

## Requisitos

- Windows 10 o Windows 11.
- No hace falta ser administrador.
- El ejecutable de esta versión ocupa unos 634 KB.

## Compilar

Hace falta Rust 1.85 o posterior.

```powershell
cargo build --release
```

El ejecutable queda en `target\release\diskora.exe`.

Análisis de prueba por consola:

```powershell
.\target\release\diskora.exe --scan C:\Users
```

## Notas

- El análisis no entra en uniones ni enlaces de carpeta, para no contar el mismo contenido dos veces.
- Las carpetas sin permiso aparecen en el recuento de elementos sin acceso.
- Enviar a la papelera usa la papelera de Windows, así que el elemento se puede recuperar.
- El dibujo es por software con Direct2D.

## Licencia

MIT
