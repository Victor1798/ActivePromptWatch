# ActivePromptWatch

ActivePromptWatch se integra al perfil del usuario de PowerShell. Al abrir PowerShell, el módulo queda cargado y observa los comandos interactivos que escribes normalmente. No tienes que anteponer el ejecutable a cada comando.

**Solo observa y avisa.** Nunca envía teclas, pulsa `Enter` ni aprueba mensajes.

## Cómo funciona

- PSReadLine marca el inicio del comando y el prompt de PowerShell marca su finalización.
- Un auxiliar Rust observa cambios en la pantalla de la consola mientras el comando está activo. Si la pantalla queda quieta, emite un sonido; los textos reconocidos como `[Y/n]`, `Press Enter` o `Password:` usan una espera menor.
- Al terminar, los comandos que duraron al menos 15 segundos emiten un sonido de finalización.
- Cada pausa produce un solo aviso hasta que vuelve a cambiar la pantalla.

La detección de pausa es heurística: depende de los cambios visibles en la pantalla. Una tarea que no cambia la pantalla durante un periodo largo puede generar un aviso, y un programa que reescribe exactamente el mismo contenido puede no mostrar actividad nueva.

## Requisitos

- Windows 11 y PowerShell interactivo con PSReadLine (Windows PowerShell 5.1 o PowerShell 7).
- Rust 1.85 o posterior, Cargo y el toolchain MSVC de Windows.
- Para compilar, las herramientas MSVC de C++ y Windows SDK.

## Compilar e instalar

Desde la carpeta del proyecto:

```powershell
cargo build --release
.\Install-ActivePromptWatch.ps1
```

El instalador copia el ejecutable y el módulo a tu carpeta de módulos de PowerShell, añade una línea de carga al perfil actual y guarda una copia de seguridad del perfil. Después, cierra y vuelve a abrir PowerShell.

Si tu política actual es `Restricted`, permite scripts locales para tu cuenta de Windows. No hace falta abrir PowerShell como administrador:

```powershell
Set-ExecutionPolicy -Scope CurrentUser -ExecutionPolicy RemoteSigned -Force
.\Install-ActivePromptWatch.ps1
```

Esto permite que el perfil cargue el módulo en las próximas sesiones. `RemoteSigned` requiere que los scripts descargados de Internet estén firmados o desbloqueados. Si una directiva de empresa (`MachinePolicy` o `UserPolicy`) controla el equipo, no podrás cambiarla desde tu cuenta; consulta `Get-ExecutionPolicy -List`. El ámbito `Process` solo sirve para una sesión y no permite que el perfil se cargue automáticamente en futuras ventanas.

## Uso

Una vez instalado, usa PowerShell normalmente. Escribe el mismo comando SSH que ya utilizas, con tu usuario y el nombre o IP reales del servidor. Por ejemplo, si `servidor-produccion` es un alias configurado en `~/.ssh/config`:

```powershell
ssh -tt servidor-produccion "sudo apt-get upgrade"
```

Valores predeterminados:

- Aviso por inactividad: 120 segundos.
- Espera para prompts reconocidos: 5 segundos.
- Aviso de finalización: comandos de 15 segundos o más.

Puedes cambiar esos valores editando `ActivePromptWatch.psm1` en la carpeta `ActivePromptWatch` dentro de `Documents\WindowsPowerShell\Modules` o `Documents\PowerShell\Modules`.

Para quitar la integración del perfil actual, ejecuta:

```powershell
.\Uninstall-ActivePromptWatch.ps1
```
