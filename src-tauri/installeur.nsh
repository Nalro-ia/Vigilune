; Si la personne coche « supprimer les données » à la désinstallation : l'historique et l'accès à la box partent aussi.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Delete "$LOCALAPPDATA\Vigilune\vigilune.db"
    Delete "$LOCALAPPDATA\Vigilune\vigilune.db-shm"
    Delete "$LOCALAPPDATA\Vigilune\vigilune.db-wal"
    Delete "$LOCALAPPDATA\Vigilune\fenetre.json"
    RMDir /r "$LOCALAPPDATA\Vigilune\listes"
    RMDir "$LOCALAPPDATA\Vigilune"
    ; Le programme s'appelait Sentinelle : son ancien dossier contient le même historique.
    Delete "$LOCALAPPDATA\Sentinelle\sentinelle.db"
    Delete "$LOCALAPPDATA\Sentinelle\sentinelle.db-shm"
    Delete "$LOCALAPPDATA\Sentinelle\sentinelle.db-wal"
    Delete "$LOCALAPPDATA\Sentinelle\fenetre.json"
    RMDir /r "$LOCALAPPDATA\Sentinelle\listes"
    RMDir "$LOCALAPPDATA\Sentinelle"
    nsExec::Exec 'cmdkey /delete:Sentinelle/Bbox'
    nsExec::Exec 'cmdkey /delete:Vigilune/Bbox'
    nsExec::Exec 'cmdkey /delete:Vigilune/Freebox'
    nsExec::Exec 'cmdkey /delete:Vigilune/Livebox'
  ${EndIf}
!macroend
