# Builds the Tools screen (Version / Plumb level / Debug pages) that is injected into the stock firmware.
# Needs arm-none-eabi-gcc. After `make`, run: python ../scripts/pack_tools_screen.py <stock t90.atk>
CC=arm-none-eabi-gcc
LD=arm-none-eabi-ld
CFLAGS=-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 -Os -ffreestanding -fno-math-errno \
       -nostdlib -fno-builtin -ffunction-sections -Wall -Wextra

tools.elf: tools.o guard.o fw.o link.ld
	$(LD) -T link.ld -Map tools.map -o $@ tools.o guard.o fw.o
	arm-none-eabi-size -A $@

tools.o: tools.c
	$(CC) $(CFLAGS) -c $< -o $@

guard.o: guard.S
	$(CC) $(CFLAGS) -c $< -o $@

fw.o: fw.S
	$(CC) $(CFLAGS) -c $< -o $@

clean:
	rm -f *.o *.elf *.map
.PHONY: clean
