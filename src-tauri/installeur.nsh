; Si la personne coche « supprimer les données » à la désinstallation : l'historique et l'accès à la box partent aussi.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Delete "$LOCALAPPDATA\Sentinelle\sentinelle.db"
    Delete "$LOCALAPPDATA\Sentinelle\sentinelle.db-shm"
    Delete "$LOCALAPPDATA\Sentinelle\sentinelle.db-wal"
    Delete "$LOCALAPPDATA\Sentinelle\fenetre.json"
    RMDir /r "$LOCALAPPDATA\Sentinelle\listes"
    RMDir "$LOCALAPPDATA\Sentinelle"
    nsExec::Exec 'cmdkey /delete:Sentinelle/Bbox'
    nsExec::Exec 'cmdkey /delete:Sentinelle/Freebox'
    nsExec::Exec 'cmdkey /delete:Sentinelle/Livebox'
  ${EndIf}
!macroend
