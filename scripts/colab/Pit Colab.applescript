-- macOS droplet. Only the chosen files are passed to the local helper.
on run
    my chooseTask({})
end run

on open droppedFiles
    my chooseTask(droppedFiles)
end open

on helperCLI()
    set homeFolder to POSIX path of (path to home folder)
    return "export PATH=" & quoted form of (homeFolder & ".local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin") & " && " & quoted form of (homeFolder & ".local/bin/pit-colab")
end helperCLI

on chooseTask(droppedFiles)
    set labels to {"Ampliar imagen a 4K", "Quitar fondo", "Crear subtítulos SRT", "Reducir ruido del video", "Separar pistas de audio", "Crear modelo 3D", "Ver saldo y sesiones"}
    set actions to {"upscale", "cutout", "transcribe", "video", "stems", "3d", "status"}
    set choice to choose from list labels with title "Pit Colab" with prompt "¿Qué quieres hacer en Google Colab?" default items {"Ver saldo y sesiones"} OK button name "Continuar" cancel button name "Cancelar"
    if choice is false then return
    repeat with i from 1 to count labels
        if item i of labels is item 1 of choice then set operation to item i of actions
    end repeat
    set tool to my helperCLI()
    try
        if operation is "status" then
            set usageText to do shell script tool & " status"
            display dialog usageText with title "Pit Colab" buttons {"Cerrar"} default button 1
            return
        end if
        if (count of droppedFiles) is 0 then set droppedFiles to choose file with prompt "Elige los archivos para Colab" with multiple selections allowed
        set numFiles to count of droppedFiles
        if numFiles is 0 then return
        set messageText to "Se enviarán " & numFiles & " archivo(s) a Google Colab. La sesión puede consumir unidades. Cada resultado se guardará junto al original."
        display dialog messageText with title (item 1 of choice) buttons {"Cancelar", "Procesar"} cancel button "Cancelar" default button "Procesar"
        set progress total steps to numFiles
        set progress description to (item 1 of choice)
        set completedCount to 0
        repeat with f in droppedFiles
            set sourcePath to POSIX path of f
            set progress additional description to sourcePath
            set resultPath to do shell script tool & " " & operation & " " & quoted form of sourcePath
            set completedCount to completedCount + 1
            set progress completed steps to completedCount
        end repeat
        display dialog ("Archivos procesados   " & completedCount & return & return & resultPath) with title "Pit Colab" buttons {"Cerrar"} default button 1
    on error errText number errNum
        if errNum is not -128 then display alert "Pit Colab" message (my shortError(errText)) as warning
    end try
end chooseTask

on shortError(errText)
    if (count characters of errText) > 700 then return text -700 thru -1 of errText
    return errText
end shortError
