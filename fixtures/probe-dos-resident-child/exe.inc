; RC.COM behind an .EXE header that asks for at least `needs` and at most
; `most` paragraphs, with CS at the PSP as a .COM has it.

	file_size = 20h + rc_end - rc
	dw 5A4Dh,file_size mod 512,(file_size+511)/512,0,2,needs,most
	dw 0FFF0h,7F0h,0,100h,0FFF0h,1Ch,0
	dw 0,0
rc:	file 'RC.COM'
rc_end:
