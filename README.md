# ActivePromptWatch

`activepromptwatch` es un wrapper de terminal interactiva escrito en Rust. Ejecuta un programa dentro de una pseudo-terminal, muestra su salida en tiempo real, reenvía las teclas que escribes y avisa cuando detecta una pausa larga o cuando el proceso termina.

**Solo observa y notifica.** Nunca envía `Enter`, respuestas ni aprobaciones por su cuenta.

## Cómo funciona

- Crea una pseudo-terminal (ConPTY en Windows) para que el comando hijo conserve el comportamiento de una sesión de consola interactiva.
- Copia la salida del proceso a la terminal y reenvía directamente la entrada del teclado al proceso.
- Emite un aviso cuando no hay actividad durante el umbral configurado. Si detecta texto común de prompt, como `[Y/n]`, `Press Enter` o `Password:`, usa el intervalo más corto de `--prompt-grace`.
- Emite otro aviso cuando el proceso termina e informa su código de salida.
- En Windows usa el sonido de alerta del sistema. El texto del aviso también aparece en la terminal.

La detección de pausa es una heurística: un comando que trabaja en silencio puede parecer detenido. Ajusta `--idle` para reducir esos avisos. Cada pausa produce un único aviso; la actividad posterior habilita avisar de una pausa nueva.

## Requisitos

- Windows 11 y una terminal interactiva como Windows Terminal, PowerShell o CMD.
- Rust 1.85 o posterior y Cargo, con el toolchain MSVC de Windows.

## Compilar

Desde la carpeta del proyecto:

```powershell
cargo build --release
```

El ejecutable se genera en:

```text
target\release\activepromptwatch.exe
```

Para invocarlo desde cualquier carpeta, agrega `target\release` al `PATH` o copia el `.exe` a una carpeta que ya esté en el `PATH`.

## Uso

Las opciones de ActivePromptWatch van antes de `--`. El comando monitoreado y todos sus argumentos van después:

```powershell
activepromptwatch --idle 90 -- ssh -tt usuario@servidor
```

Para vigilar una actualización remota:

```powershell
activepromptwatch --idle 120 -- ssh -tt usuario@servidor "sudo apt-get upgrade"
```

También puedes ejecutar una sesión de PowerShell dentro del wrapper:

```powershell
activepromptwatch --idle 300 -- powershell.exe -NoLogo
```

Opciones disponibles:

```text
--idle, -i <SEGUNDOS>       Pausa general antes del aviso (por defecto: 90)
--prompt-grace <SEGUNDOS>   Silencio tras un prompt reconocido (por defecto: 5)
--no-bell                   Desactiva el sonido y conserva el aviso visual
--help                      Muestra la ayuda
--version                   Muestra la versión
```

Ejemplo con ambos intervalos personalizados:

```powershell
activepromptwatch --idle 180 --prompt-grace 8 -- ssh -tt usuario@servidor "sudo apt-get dist-upgrade"
```

El wrapper devuelve el código de salida del proceso monitoreado. Para comandos SSH interactivos, `-tt` fuerza la asignación de una pseudo-terminal remota. Si no escuchas el sonido, revisa que Windows o Windows Terminal no tenga silenciadas las alertas del sistema.
